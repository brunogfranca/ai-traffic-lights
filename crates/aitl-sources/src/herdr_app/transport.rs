//! Connections to herdr-core: Unix socket (macOS, Linux/WSL) or Windows named pipe.

use crate::herdr::session::HerdrTransport;
use crate::hook::Endpoint;
use std::path::PathBuf;

/// The local herdr-core endpoint. `HC_SOCKET` overrides the default:
/// Windows `herdr-core-<USERNAME>-default.sock` (named pipe),
/// macOS `~/.local/state/herdr-core/default/default.sock`,
/// Linux `$XDG_RUNTIME_DIR/herdr-core/default.sock` (else `/run/user/<uid>/…`).
pub fn socket_path() -> Endpoint {
    if let Some(s) = std::env::var_os("HC_SOCKET").filter(|s| !s.is_empty()) {
        let s = s.to_string_lossy().to_string();
        return if s.contains('/') { Endpoint::UnixPath(s.into()) } else { Endpoint::WindowsPipe(s) };
    }
    if cfg!(windows) {
        let user = std::env::var("USERNAME").unwrap_or_default();
        return Endpoint::WindowsPipe(format!("herdr-core-{user}-default.sock"));
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        return Endpoint::UnixPath(home.join(".local/state/herdr-core/default/default.sock"));
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", uid())));
    Endpoint::UnixPath(runtime.join("herdr-core/default.sock"))
}

#[cfg(unix)]
fn uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0)
}

#[cfg(not(unix))]
fn uid() -> u32 {
    0
}

/// A transport for an endpoint.
pub fn transport_for(ep: &Endpoint) -> Box<dyn HerdrTransport> {
    match ep {
        #[cfg(unix)]
        Endpoint::UnixPath(p) => Box::new(crate::herdr::unix::UnixTransport { path: p.clone() }),
        #[cfg(not(unix))]
        Endpoint::UnixPath(_) => Box::new(Unavailable),
        Endpoint::WindowsPipe(name) => Box::new(PipeTransport { name: name.clone() }),
    }
}

#[cfg(not(unix))]
struct Unavailable;

#[cfg(not(unix))]
impl HerdrTransport for Unavailable {
    fn open(&mut self) -> std::io::Result<crate::herdr::session::Conn> {
        Err(std::io::Error::other("unix sockets are not available here"))
    }
}

/// herdr-core over a local socket by name (the Windows named pipe).
pub struct PipeTransport {
    pub name: String,
}

impl HerdrTransport for PipeTransport {
    fn open(&mut self) -> std::io::Result<crate::herdr::session::Conn> {
        use interprocess::local_socket::{prelude::*, GenericNamespaced, Stream};
        use std::io::{BufRead, BufReader, Write};
        use std::sync::mpsc;
        let stream = Stream::connect(self.name.as_str().to_ns_name::<GenericNamespaced>()?)?;
        // `&Stream` reads and writes, so one shared stream serves both threads.
        let reader = std::sync::Arc::new(stream);
        let writer = reader.clone();
        let (tx, to_write) = mpsc::channel::<String>();
        let (from_read, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut w: &Stream = &writer;
            for line in to_write {
                if writeln!(w, "{line}").and_then(|_| w.flush()).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(&*reader).lines() {
                let Ok(line) = line else { return };
                if from_read.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(crate::herdr::session::Conn { tx, rx })
    }
}
