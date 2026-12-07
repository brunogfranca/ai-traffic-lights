//! Herdr over its Unix socket (macOS, Linux).

use super::session::{Conn, HerdrTransport};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc;

/// `$HERDR_SOCKET_PATH`, or `~/.config/herdr/herdr.sock`.
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HERDR_SOCKET_PATH").filter(|p| !p.is_empty()) {
        return p.into();
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/herdr/herdr.sock")
}

pub struct UnixTransport {
    pub path: PathBuf,
}

impl HerdrTransport for UnixTransport {
    /// One socket connection, with a reader thread and a writer thread.
    fn open(&mut self) -> std::io::Result<Conn> {
        let stream = UnixStream::connect(&self.path)?;
        let mut writer = stream.try_clone()?;
        let (tx, to_write) = mpsc::channel::<String>();
        let (from_read, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in to_write {
                if writeln!(writer, "{line}").is_err() {
                    break;
                }
            }
            // The Conn was dropped (or the socket broke): close both directions,
            // which also ends the reader thread.
            let _ = writer.shutdown(std::net::Shutdown::Both);
        });
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { return };
                if from_read.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(Conn { tx, rx })
    }
}
