//! Windows named pipe client for cyder-can-utils 0.2.x.
pub use crate::local::{CanServerConfig, LocalCan as CyderCanWindows};

#[deprecated(note = "use crosscan::CyderCanWindows instead")]
pub type WindowsCan = CyderCanWindows;

impl CyderCanWindows {
    /// Immediate legacy open. Use connect_reader().await for admission checks and busy-pipe retries.
    pub fn open_read_only(channel: &str) -> std::io::Result<Self> {
        Self::legacy(channel, true, false)
    }

    /// Immediate legacy open. Use connect_writer().await for admission checks and busy-pipe retries.
    pub fn open_write_only(channel: &str) -> std::io::Result<Self> {
        Self::legacy(channel, false, true)
    }
}
