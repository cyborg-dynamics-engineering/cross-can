//! Local Unix socket client for cyder-can-utils 0.2.x.
pub use crate::local::{CanServerConfig, LocalCan as MacCan};

impl MacCan {
    pub async fn open_read_only(channel: &str) -> std::io::Result<Self> {
        Self::connect_reader(channel).await
    }

    pub async fn open_write_only(channel: &str) -> std::io::Result<Self> {
        Self::connect_writer(channel).await
    }
}
