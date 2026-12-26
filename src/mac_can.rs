//! Local Unix socket client for cyder-can-utils 0.2.x.
pub use crate::local::{CanServerConfig, LocalCan as CyderCanMac};

#[deprecated(note = "use crosscan::CyderCanMac instead")]
pub type MacCan = CyderCanMac;

impl CyderCanMac {
    pub async fn open_read_only(channel: &str) -> std::io::Result<Self> {
        Self::connect_reader(channel).await
    }

    pub async fn open_write_only(channel: &str) -> std::io::Result<Self> {
        Self::connect_writer(channel).await
    }
}
