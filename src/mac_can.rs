//! Local client for the three Unix sockets exposed by cyder-can-utils 0.2.x.
use crate::{CanInterface, can::CanFrame};
use semver::{Version, VersionReq};
use serde::Deserialize;
use std::{fs, io, os::unix::fs::MetadataExt, path::PathBuf};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
};

#[derive(Debug, Deserialize)]
pub struct CanServerConfig {
    pub bitrate: Option<u32>,
    pub version: String,
}

/// A connection to a running canserver channel, such as `can0`.
pub struct MacCan {
    base: PathBuf,
    reader: Option<BufReader<UnixStream>>,
    writer: Option<UnixStream>,
}

fn channel_base(channel: &str) -> io::Result<PathBuf> {
    if channel.is_empty()
        || channel.len() > 40
        || !channel
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid canserver channel name",
        ));
    }
    // Match canserver's private directory and reject symlinks or foreign owners.
    let uid = unsafe { libc::geteuid() };
    let dir = PathBuf::from(format!("/tmp/win-can-utils-{uid}"));
    let metadata = fs::symlink_metadata(&dir)?;
    if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Insecure canserver directory",
        ));
    }
    Ok(dir.join(format!("can_{}", channel.to_ascii_lowercase())))
}

impl MacCan {
    async fn connect(&self, direction: &str) -> io::Result<UnixStream> {
        let mut path = self.base.as_os_str().to_owned();
        path.push(format!("_{direction}.sock"));
        UnixStream::connect(path).await
    }

    /// Fetch the current configuration. The server closes the socket after one JSON record.
    pub async fn get_config(&self) -> io::Result<CanServerConfig> {
        let mut data = Vec::new();
        self.connect("config_out")
            .await?
            .take(256)
            .read_to_end(&mut data)
            .await?;
        if data.len() > 255 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Oversized canserver config",
            ));
        }
        let config: CanServerConfig = serde_json::from_slice(&data)?;
        let version = Version::parse(&config.version).map_err(io::Error::other)?;
        if !VersionReq::parse(">=0.2, <0.3").unwrap().matches(&version) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Expected cyder-can-utils 0.2.x, found {version}"),
            ));
        }
        Ok(config)
    }

    async fn open_channel(channel: &str, read: bool, write: bool) -> io::Result<Self> {
        let mut client = Self {
            base: channel_base(channel)?,
            reader: None,
            writer: None,
        };
        client.get_config().await?;
        if read {
            client.reader = Some(BufReader::new(client.connect("out").await?));
        }
        if write {
            client.writer = Some(client.connect("in").await?);
        }
        Ok(client)
    }

    /// Receive frames without occupying the server's transmit connection.
    pub async fn open_read_only(channel: &str) -> io::Result<Self> {
        Self::open_channel(channel, true, false).await
    }

    /// Send frames without occupying the server's receive connection.
    pub async fn open_write_only(channel: &str) -> io::Result<Self> {
        Self::open_channel(channel, false, true).await
    }
}

impl CanInterface for MacCan {
    async fn open(channel: &str) -> io::Result<Self> {
        Self::open_channel(channel, true, true).await
    }

    async fn get_bitrate(&mut self) -> io::Result<Option<u32>> {
        Ok(self.get_config().await?.bitrate)
    }

    async fn read_frame(&mut self) -> io::Result<CanFrame> {
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Write-only channel"))?;
        let len = reader.read_u8().await? as usize;
        let mut buf = [0; 255];
        reader.read_exact(&mut buf[..len]).await?;
        let (frame, consumed) = bincode::serde::decode_from_slice::<CanFrame, _>(
            &buf[..len],
            bincode::config::standard(),
        )
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if consumed != len || frame.dlc() > 8 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid CAN frame",
            ));
        }
        Ok(frame)
    }

    async fn write_frame(&mut self, frame: CanFrame) -> io::Result<()> {
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Read-only channel"))?;
        // Only the client-to-server direction uses a trailing newline.
        let mut bytes = bincode::serde::encode_to_vec(frame, bincode::config::standard())
            .map_err(io::Error::other)?;
        bytes.push(b'\n');
        writer.write_all(&bytes).await
    }
}
