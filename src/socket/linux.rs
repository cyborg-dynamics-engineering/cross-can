use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::time::Duration;

use socketcan::id::{CAN_EFF_FLAG, CAN_RTR_FLAG, FdFlags};
use socketcan::{
    CanAnyFrame, CanDataFrame, CanFdFrame, CanFdSocket, CanFilter, EmbeddedFrame, ExtendedId, Id,
    Socket as _, SocketOptions, StandardId,
};

use super::{Filter, Frame};

pub(super) struct Socket(CanFdSocket);

impl Socket {
    pub(super) fn open(interface: &str) -> io::Result<Self> {
        let socket = CanFdSocket::open(interface)?;
        socket.set_recv_timestamp(true)?;
        Ok(Self(socket))
    }

    pub(super) fn set_nonblocking(&self, enabled: bool) -> io::Result<()> {
        self.0.set_nonblocking(enabled)
    }

    pub(super) fn set_filters(&self, filters: Option<&[Filter]>) -> io::Result<()> {
        match filters {
            None => self.0.set_filter_accept_all(),
            Some([]) => self.0.set_filter_drop_all(),
            Some(filters) => {
                let filters: Vec<_> = filters
                    .iter()
                    .map(|filter| {
                        let width = if filter.extended { CAN_EFF_FLAG } else { 0 };
                        CanFilter::new(filter.id | width, filter.mask | CAN_EFF_FLAG | CAN_RTR_FLAG)
                    })
                    .collect();
                self.0.set_filters(&filters)
            }
        }
    }

    pub(super) fn write_frame(&self, frame: &Frame) -> io::Result<()> {
        let id = if frame.is_extended() {
            Id::Extended(ExtendedId::new(frame.id()).unwrap())
        } else {
            Id::Standard(StandardId::new(frame.id() as u16).unwrap())
        };
        let native = if frame.is_fd() {
            let flags = if frame.bit_rate_switch() {
                FdFlags::BRS
            } else {
                FdFlags::empty()
            };
            CanFdFrame::with_flags(id, frame.data(), flags).map(CanAnyFrame::Fd)
        } else {
            CanDataFrame::new(id, frame.data()).map(CanAnyFrame::Normal)
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.0.write_frame(&native)
    }

    pub(super) fn read_one(&self) -> io::Result<Option<(Frame, Duration)>> {
        let (frame, stamp) = self.0.read_frame_with_timestamps()?;
        let (id, extended) = match frame.id() {
            Id::Standard(id) => (u32::from(id.as_raw()), false),
            Id::Extended(id) => (id.as_raw(), true),
        };
        let frame = match frame {
            CanAnyFrame::Normal(f) => Frame::classic(id, extended, f.data())?,
            CanAnyFrame::Fd(f) => Frame::fd(id, extended, f.data(), f.is_brs())?,
            _ => return Ok(None),
        };
        let age = stamp
            .socket
            .and_then(|at| at.elapsed().ok())
            .unwrap_or_default();
        Ok(Some((frame, age)))
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_raw_socket().as_fd()
    }
}
