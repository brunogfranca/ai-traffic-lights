//! Receives hook lines from `aitl-hook` and forwards them to the core as messages.

use crate::hook::Endpoint;
use crate::wire::{decode, HookLine, MAX_LINE};
use aitl_core::Message;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Running listener. Counts lines that were not valid hook lines.
pub struct ListenerHandle {
    pub bad_lines: Arc<AtomicU64>,
    stopping: Arc<AtomicBool>,
    endpoint: Endpoint,
}

impl ListenerHandle {
    /// Stops accepting new connections (wakes the accept loop with one dummy connect).
    pub fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        crate::hook::send(&self.endpoint, "", std::time::Duration::from_millis(200));
    }
}

/// Turns a decoded hook line into a core message (e.g. adding the Herdr app workspace).
pub type Converter = Arc<dyn Fn(HookLine) -> Message + Send + Sync>;

/// Starts accepting connections; each line becomes `Message::Hook` on `out`.
pub fn spawn_listener(endpoint: Endpoint, out: Sender<Message>) -> std::io::Result<ListenerHandle> {
    spawn_listener_with(endpoint, out, Arc::new(|l: HookLine| l.into()))
}

/// Like `spawn_listener`, with a custom conversion from hook line to message.
pub fn spawn_listener_with(endpoint: Endpoint, out: Sender<Message>, convert: Converter) -> std::io::Result<ListenerHandle> {
    use interprocess::local_socket::{prelude::*, GenericFilePath, GenericNamespaced, ListenerOptions};
    let name = match &endpoint {
        Endpoint::UnixPath(p) => {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let _ = std::fs::remove_file(p); // a stale socket from a previous run
            p.as_path().to_fs_name::<GenericFilePath>()?
        }
        Endpoint::WindowsPipe(n) => n.as_str().to_ns_name::<GenericNamespaced>()?,
    };
    let listener = ListenerOptions::new().name(name).create_sync()?;
    let bad_lines = Arc::new(AtomicU64::new(0));
    let stopping = Arc::new(AtomicBool::new(false));
    let (bad, stop) = (bad_lines.clone(), stopping.clone());
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let Ok(conn) = conn else { continue };
            let (out, bad, convert) = (out.clone(), bad.clone(), convert.clone());
            std::thread::spawn(move || read_lines(conn, &out, &bad, &convert));
        }
    });
    Ok(ListenerHandle { bad_lines, stopping, endpoint })
}

/// Reads newline-separated hook lines until the sender closes the connection.
fn read_lines(conn: impl Read, out: &Sender<Message>, bad: &AtomicU64, convert: &Converter) {
    let mut reader = BufReader::new(conn);
    let mut buf = Vec::new();
    loop {
        match read_capped_line(&mut reader, &mut buf) {
            Ok(None) => return,
            Ok(Some(true)) => {
                let text = String::from_utf8_lossy(&buf);
                if text.trim().is_empty() {
                    continue;
                }
                match decode(&text) {
                    Some(line) => {
                        let _ = out.send(convert(line));
                    }
                    None => {
                        bad.fetch_add(1, Ordering::SeqCst);
                    }
                }
            }
            Ok(Some(false)) => {
                bad.fetch_add(1, Ordering::SeqCst);
            }
            Err(_) => return,
        }
    }
}

/// One line into `buf` (without the newline). `Some(false)` when the line was
/// longer than `MAX_LINE`: its bytes are skipped up to the next newline.
/// `None` at end of input.
fn read_capped_line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    buf.clear();
    let mut overflow = false;
    let mut read_any = false;
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(if read_any { Some(!overflow) } else { None });
        }
        read_any = true;
        let (take, done) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (i, true),
            None => (chunk.len(), false),
        };
        if !overflow {
            if buf.len() + take > MAX_LINE {
                overflow = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&chunk[..take]);
            }
        }
        reader.consume(if done { take + 1 } else { take });
        if done {
            return Ok(Some(!overflow));
        }
    }
}
