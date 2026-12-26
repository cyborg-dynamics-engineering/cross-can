#![cfg(target_os = "macos")]
use crosscan::{CanInterface, CyderCanMac, can::CanFrame};
use std::{fs, io, os::unix::fs::DirBuilderExt, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
};

struct Endpoint(UnixListener, PathBuf);
impl Endpoint {
    fn bind(channel: &str, suffix: &str) -> io::Result<Self> {
        let dir = PathBuf::from(format!("/tmp/win-can-utils-{}", unsafe { libc::geteuid() }));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let path = dir.join(format!("can_{channel}_{suffix}.sock"));
        Ok(Self(UnixListener::bind(&path)?, path))
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.1);
    }
}

#[tokio::test]
async fn duplex_uses_server_framing_and_refreshes_bitrate() -> io::Result<()> {
    let channel = format!("mac-test-{}", std::process::id());
    let config = Endpoint::bind(&channel, "config_out")?;
    let input = Endpoint::bind(&channel, "in")?;
    let output = Endpoint::bind(&channel, "out")?;
    let server = async {
        for rate in [500000, 250000] {
            let (mut stream, _) = config.0.accept().await?;
            stream
                .write_all(format!(r#"{{"version":"0.2.1","bitrate":{rate}}}"#).as_bytes())
                .await?;
        }
        let (mut tx, _) = input.0.accept().await?;
        let (mut rx, _) = output.0.accept().await?;
        // Standard frame 0x23, padded data, DLC, three flags and absent timestamp.
        let payload = [0x23, 10, 255, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0];
        let mut bytes = [0; 15];
        tx.read_exact(&mut bytes).await?;
        assert_eq!(bytes[..14], payload);
        assert_eq!(bytes[14], b'\n');
        rx.write_u8(14).await?;
        rx.write_all(&payload).await?;
        rx.write_all(&[1, 0]).await?;
        Ok::<_, io::Error>(())
    };
    let client = async {
        let mut bus = CyderCanMac::open(&channel.to_uppercase()).await?;
        assert_eq!(bus.get_bitrate().await?, Some(250000));
        let frame = CanFrame::new(0x23, &[10, 255]).unwrap();
        bus.write_frame(frame.clone()).await?;
        assert_eq!(bus.read_frame().await?, frame);
        assert_eq!(
            bus.read_frame().await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        Ok::<_, io::Error>(())
    };
    tokio::time::timeout(Duration::from_secs(3), async {
        tokio::try_join!(server, client)
    })
    .await??;
    Ok(())
}

#[tokio::test]
async fn rejects_invalid_names_and_incompatible_servers() -> io::Result<()> {
    for name in ["", "../can0", &"a".repeat(41)] {
        assert!(
            matches!(CyderCanMac::open(name).await, Err(e) if e.kind()==io::ErrorKind::InvalidInput)
        );
    }
    let channel = format!("mac-version-{}", std::process::id());
    let config = Endpoint::bind(&channel, "config_out")?;
    let server = async {
        let (mut stream, _) = config.0.accept().await?;
        stream
            .write_all(br#"{"version":"0.3.0","bitrate":null}"#)
            .await
    };
    let (result, sent) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(CyderCanMac::open(&channel), server)
    })
    .await?;
    sent?;
    assert!(matches!(result,Err(e) if e.kind()==io::ErrorKind::Unsupported));
    Ok(())
}
