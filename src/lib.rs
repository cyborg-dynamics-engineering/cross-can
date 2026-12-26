pub mod can;
pub mod protocol;
#[cfg(target_os = "windows")]
pub mod service;
use can::CanFrame;

/// A generic async CAN interface for reading and writing CAN frames
pub trait CanInterface: Sized {
    /// Opens a CAN interface
    fn open(interface: &str) -> impl std::future::Future<Output = std::io::Result<Self>> + Send;

    /// Read a single CAN frame from the interface
    fn read_frame(&mut self)
    -> impl std::future::Future<Output = std::io::Result<CanFrame>> + Send;

    /// Write a single CAN frame from the interface
    fn write_frame(
        &mut self,
        frame: CanFrame,
    ) -> impl std::future::Future<Output = std::io::Result<()>> + Send;

    /// Returns the bitrate of the CAN bus. Returns None if no bitrate is configured
    fn get_bitrate(
        &mut self,
    ) -> impl std::future::Future<Output = std::io::Result<Option<u32>>> + Send;
}

#[cfg(target_os = "macos")]
pub mod mac_can;
#[cfg(target_os = "macos")]
pub use mac_can::CyderCanMac;

#[cfg(target_os = "linux")]
pub mod lin_can;
#[cfg(target_os = "linux")]
pub use lin_can::CyderCanLinux;

#[cfg(target_os = "windows")]
pub mod win_can;
#[cfg(target_os = "windows")]
pub use win_can::CyderCanWindows;

#[cfg(any(target_os = "macos", windows))]
mod local;

#[cfg(any(target_os = "macos", windows))]
impl CanInterface for local::LocalCan {
    async fn open(channel: &str) -> std::io::Result<Self> {
        Self::open_channel(channel, true, true).await
    }

    async fn read_frame(&mut self) -> std::io::Result<CanFrame> {
        self.read().await
    }

    async fn write_frame(&mut self, frame: CanFrame) -> std::io::Result<()> {
        self.write(frame).await
    }

    async fn get_bitrate(&mut self) -> std::io::Result<Option<u32>> {
        Ok(self.get_config().await?.bitrate)
    }
}
