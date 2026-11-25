use std::io;

use tokio::io::unix::AsyncFd;

use crate::CanInterface;
use crate::can::CanFrame;
use crate::socket::{Frame, Socket};

/// A classic CAN connection to a UDP peer on macOS.
pub struct MacCan(AsyncFd<Socket>);

impl CanInterface for MacCan {
    async fn open(interface: &str) -> io::Result<Self> {
        let socket = Socket::open(interface)?;
        socket.set_nonblocking(true)?;
        let socket = unsafe { AsyncFd::register(socket) }.map_err(|e| e.into_parts().1)?;
        Ok(Self(socket))
    }

    async fn read_frame(&mut self) -> io::Result<CanFrame> {
        loop {
            let (frame, _) = self
                .0
                .async_io(tokio::io::Interest::READABLE, Socket::read_frame)
                .await?;
            if !frame.is_fd() {
                let frame = if frame.is_extended() {
                    CanFrame::new_eff(frame.id(), frame.data())
                } else {
                    CanFrame::new(frame.id(), frame.data())
                };
                return frame.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
            }
        }
    }

    async fn write_frame(&mut self, frame: CanFrame) -> io::Result<()> {
        if frame.is_rtr() || frame.is_error() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "UDP CAN carries data frames",
            ));
        }
        let frame = Frame::classic(frame.id(), frame.is_extended(), frame.data())?;
        self.0
            .async_io(tokio::io::Interest::WRITABLE, |socket| {
                socket.write_frame(&frame)
            })
            .await
    }

    async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        Ok(None)
    }
}
