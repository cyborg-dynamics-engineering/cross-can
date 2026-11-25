//! Blocking and nonblocking CAN data sockets on Unix.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;

const MAX_DATA: usize = 64;
const EXTENDED: u32 = 1 << 31;
const BRS: u32 = 1 << 30;
const FD: u32 = 1 << 29;

/// A classic CAN or CAN FD data frame. The legacy `can::CanFrame` is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    id: u32,
    extended: bool,
    fd: bool,
    brs: bool,
    len: usize,
    data: [u8; MAX_DATA],
}

impl Frame {
    pub fn classic(id: u32, extended: bool, data: &[u8]) -> io::Result<Self> {
        Self::new(id, extended, data, false, false)
    }

    pub fn fd(id: u32, extended: bool, data: &[u8], brs: bool) -> io::Result<Self> {
        Self::new(id, extended, data, true, brs)
    }

    fn new(id: u32, extended: bool, data: &[u8], fd: bool, brs: bool) -> io::Result<Self> {
        let id_max = if extended { FD - 1 } else { 0x7ff };
        let mtu = if fd { MAX_DATA } else { 8 };
        if id > id_max || data.len() > mtu {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut buf = [0; MAX_DATA];
        buf[..data.len()].copy_from_slice(data);
        Ok(Self {
            id,
            extended,
            fd,
            brs,
            len: data.len(),
            data: buf,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn is_extended(&self) -> bool {
        self.extended
    }
    pub fn is_fd(&self) -> bool {
        self.fd
    }
    pub fn bit_rate_switch(&self) -> bool {
        self.brs
    }
    pub fn data(&self) -> &[u8] {
        &self.data[..self.len]
    }

    fn encode(&self, buf: &mut [u8; 4 + MAX_DATA]) -> usize {
        let word = self.id
            | (u32::from(self.extended) * EXTENDED)
            | (u32::from(self.fd) * FD)
            | (u32::from(self.brs) * BRS);
        buf[..4].copy_from_slice(&word.to_le_bytes());
        buf[4..4 + self.len].copy_from_slice(self.data());
        4 + self.len
    }

    fn decode(buf: &[u8]) -> Option<Self> {
        let (head, data) = buf.split_first_chunk::<4>()?;
        let word = u32::from_le_bytes(*head);
        let fd = word & FD != 0;
        let brs = word & BRS != 0;
        if brs && !fd {
            return None;
        }
        Self::new(word & (FD - 1), word & EXTENDED != 0, data, fd, brs).ok()
    }
}

/// A data frame passes when its identifier width and masked identifier match.
#[derive(Clone, Copy)]
pub struct Filter {
    pub id: u32,
    pub mask: u32,
    pub extended: bool,
}

impl Filter {
    fn accepts(&self, frame: &Frame) -> bool {
        frame.extended == self.extended && (frame.id ^ self.id) & self.mask == 0
    }
}

/// A CAN socket. Clones share one connection and receive queue. Use one reader per connection.
#[derive(Clone)]
pub struct Socket(Arc<Backend>);

enum Backend {
    #[cfg(target_os = "linux")]
    Linux(linux::Socket),
    Udp {
        socket: UdpSocket,
        peer: SocketAddr,
        filters: RwLock<Option<Vec<Filter>>>,
    },
}

impl Socket {
    /// Opens a Linux CAN interface name or a `udp://local-address@peer-address` pair.
    pub fn open(interface: &str) -> io::Result<Self> {
        if let Some((local, peer)) = Self::udp_addresses(interface)? {
            let socket = UdpSocket::bind(local)?;
            if local.is_ipv4() != peer.is_ipv4() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the UDP CAN addresses must use the same address family",
                ));
            }
            return Ok(Self(Arc::new(Backend::Udp {
                socket,
                peer,
                filters: RwLock::new(None),
            })));
        }
        #[cfg(target_os = "linux")]
        return Ok(Self(Arc::new(Backend::Linux(linux::Socket::open(
            interface,
        )?))));
        #[cfg(not(target_os = "linux"))]
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "use udp://local-address@peer-address for CAN on this platform",
        ))
    }

    /// Parses the two addresses of a UDP connection. Returns `None` for a native interface name.
    pub fn udp_addresses(interface: &str) -> io::Result<Option<(SocketAddr, SocketAddr)>> {
        let Some(addresses) = interface.strip_prefix("udp://") else {
            return Ok(None);
        };
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected udp://local-address@peer-address with numeric IPs and ports",
            )
        };
        let (local, peer) = addresses.split_once('@').ok_or_else(invalid)?;
        let local: SocketAddr = local.parse().map_err(|_| invalid())?;
        let peer: SocketAddr = peer.parse().map_err(|_| invalid())?;
        if peer.port() == 0 || local == peer {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the UDP CAN peer must have a nonzero port and differ from the local address",
            ));
        }
        Ok(Some((local, peer)))
    }

    pub fn set_nonblocking(&self, enabled: bool) -> io::Result<()> {
        match self.0.as_ref() {
            #[cfg(target_os = "linux")]
            Backend::Linux(socket) => socket.set_nonblocking(enabled),
            Backend::Udp { socket, .. } => socket.set_nonblocking(enabled),
        }
    }

    /// Sets the receive filters. `None` accepts all data, and an empty slice drops all data.
    pub fn set_filters(&self, filters: Option<&[Filter]>) -> io::Result<()> {
        match self.0.as_ref() {
            #[cfg(target_os = "linux")]
            Backend::Linux(socket) => socket.set_filters(filters),
            Backend::Udp {
                filters: current, ..
            } => {
                *current.write().unwrap() = filters.map(<[Filter]>::to_vec);
                Ok(())
            }
        }
    }

    pub fn write_frame(&self, frame: &Frame) -> io::Result<()> {
        match self.0.as_ref() {
            #[cfg(target_os = "linux")]
            Backend::Linux(socket) => socket.write_frame(frame),
            Backend::Udp { socket, peer, .. } => {
                let mut buf = [0; 4 + MAX_DATA];
                let len = frame.encode(&mut buf);
                socket.send_to(&buf[..len], peer)?;
                Ok(())
            }
        }
    }

    /// Reads a data frame with its receive age. UDP frames are timestamped at delivery (zero age).
    pub fn read_frame(&self) -> io::Result<(Frame, Duration)> {
        loop {
            if let Some(frame) = self.read_one()? {
                return Ok(frame);
            }
        }
    }

    pub fn read_frame_timeout(&self, timeout: Duration) -> io::Result<(Frame, Duration)> {
        let start = Instant::now();
        loop {
            let left = timeout.saturating_sub(start.elapsed());
            let mut fd = libc::pollfd {
                fd: self.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let millis = left
                .as_millis()
                .max(u128::from(!left.is_zero()))
                .min(i32::MAX as u128);
            match unsafe { libc::poll(&mut fd, 1, millis as i32) } {
                0 if start.elapsed() >= timeout => return Err(io::ErrorKind::TimedOut.into()),
                0 => continue,
                -1 => {
                    let err = io::Error::last_os_error();
                    if err.kind() != io::ErrorKind::Interrupted {
                        return Err(err);
                    }
                }
                _ => match self.read_one() {
                    Ok(Some(frame)) => return Ok(frame),
                    Ok(None) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(e) => return Err(e),
                },
            }
            if start.elapsed() >= timeout {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }

    fn read_one(&self) -> io::Result<Option<(Frame, Duration)>> {
        match self.0.as_ref() {
            #[cfg(target_os = "linux")]
            Backend::Linux(socket) => socket.read_one(),
            Backend::Udp {
                socket,
                peer,
                filters,
            } => {
                let mut buf = [0; 5 + MAX_DATA];
                let (len, from) = socket.recv_from(&mut buf)?;
                if from != *peer {
                    return Ok(None);
                }
                Ok(Frame::decode(&buf[..len])
                    .filter(|f| {
                        filters
                            .read()
                            .unwrap()
                            .as_ref()
                            .is_none_or(|set| set.iter().any(|filter| filter.accepts(f)))
                    })
                    .map(|frame| (frame, Duration::ZERO)))
            }
        }
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self.0.as_ref() {
            #[cfg(target_os = "linux")]
            Backend::Linux(socket) => socket.as_fd(),
            Backend::Udp { socket, .. } => socket.as_fd(),
        }
    }
}

impl AsRawFd for Socket {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.as_fd().as_raw_fd()
    }
}

/// Whether a nonblocking write can be retried when the interface has room.
pub fn is_queue_full(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock || error.raw_os_error() == Some(libc::ENOBUFS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_preserves_fd_flags_and_only_receives_filtered_frames_from_its_peer() {
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let socket =
            Socket::open(&format!("udp://127.0.0.1:0@{}", peer.local_addr().unwrap())).unwrap();
        socket
            .set_filters(Some(&[Filter {
                id: 0x123,
                mask: 0x7ff,
                extended: true,
            }]))
            .unwrap();

        let frame = Frame::fd(0x123, true, &[0xa5; 64], true).unwrap();
        socket.clone().write_frame(&frame).unwrap();
        let mut buf = [0; 4 + MAX_DATA];
        let (len, local) = peer.recv_from(&mut buf).unwrap();
        assert_eq!(len, 68);
        assert_eq!(&buf[..4], &0xe000_0123u32.to_le_bytes());
        assert_eq!(&buf[4..], &[0xa5; 64]);

        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        other.send_to(&buf, local).unwrap();
        peer.send_to(&[0x23, 1, 0, 0, 7], local).unwrap();
        assert_eq!(
            socket
                .read_frame_timeout(Duration::from_millis(20))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );

        peer.send_to(&buf, local).unwrap();
        assert_eq!(
            socket.read_frame_timeout(Duration::from_secs(1)).unwrap(),
            (frame, Duration::ZERO)
        );
    }
}
