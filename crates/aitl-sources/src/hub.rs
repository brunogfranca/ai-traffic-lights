//! Runs every source and funnels their messages into one channel.

use crate::hook::{default_endpoint, Endpoint};
use crate::listener::{spawn_listener, ListenerHandle};
use aitl_core::{Message, Workspace};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub struct SourcesConfig {
    pub herdr_enabled: bool,
    /// WSL distros to watch (Windows only; ignored elsewhere).
    pub wsl_distros: Vec<String>,
    /// Override the hook endpoint (tests); `None` uses the OS default.
    pub endpoint: Option<Endpoint>,
}

/// Running sources. Dropping it doesn't stop them; call `stop`.
pub struct Hub {
    out: Sender<Message>,
    herdr: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    wsl: Arc<Mutex<Vec<String>>>,
    listener: ListenerHandle,
}

impl Hub {
    /// Turning Herdr off ends its sessions and tells the core, so Herdr rows go
    /// (sent even if it was already off: the core treats it as a no-op).
    pub fn set_herdr_enabled(&self, on: bool) {
        self.herdr.store(on, Ordering::SeqCst);
        if !on {
            let _ = self.out.send(Message::WorkspaceDisconnected(Workspace::Herdr));
        }
    }

    pub fn set_wsl_distros(&self, distros: Vec<String>) {
        if let Ok(mut d) = self.wsl.lock() {
            *d = distros;
        }
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        self.listener.stop();
    }
}

pub fn start(cfg: SourcesConfig, out: Sender<Message>) -> std::io::Result<Hub> {
    let listener = spawn_listener(cfg.endpoint.unwrap_or_else(default_endpoint), out.clone())?;
    let herdr = Arc::new(AtomicBool::new(cfg.herdr_enabled));
    let stop = Arc::new(AtomicBool::new(false));
    let wsl = Arc::new(Mutex::new(cfg.wsl_distros));

    #[cfg(unix)]
    {
        let (out, herdr, stop) = (out.clone(), herdr.clone(), stop.clone());
        std::thread::spawn(move || native_herdr(out, herdr, stop));
    }
    #[cfg(windows)]
    {
        let (out, herdr, stop, wsl) = (out.clone(), herdr.clone(), stop.clone(), wsl.clone());
        let view = Arc::new(Mutex::new(crate::herdr_app::protocol::View { all_machines: true, ..Default::default() }));
        std::thread::spawn(move || crate::wsl::supervisor::supervise_wsl(wsl, herdr, view, out, stop));
    }
    Ok(Hub { out, herdr, stop, wsl, listener })
}

/// macOS/Linux: Herdr's own socket. Sessions run only while Herdr is enabled.
#[cfg(unix)]
fn native_herdr(out: Sender<Message>, herdr: Arc<AtomicBool>, stop: Arc<AtomicBool>) {
    use crate::herdr::{session::HerdrTransport, supervisor::supervise, unix::{socket_path, UnixTransport}};
    use std::time::Duration;
    while !stop.load(Ordering::SeqCst) {
        if !herdr.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        }
        // Ends when the app stops or Herdr is turned off.
        let session_stop = Arc::new(AtomicBool::new(false));
        let (ss, st, hd) = (session_stop.clone(), stop.clone(), herdr.clone());
        std::thread::spawn(move || {
            while !ss.load(Ordering::SeqCst) {
                if st.load(Ordering::SeqCst) || !hd.load(Ordering::SeqCst) {
                    ss.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let sleeper = session_stop.clone();
        supervise(
            || Box::new(UnixTransport { path: socket_path() }) as Box<dyn HerdrTransport>,
            out.clone(),
            session_stop.clone(),
            move |d| {
                // Back off, but wake early if stopping.
                let steps = (d.as_millis() / 100).max(1);
                for _ in 0..steps {
                    if sleeper.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            },
        );
        session_stop.store(true, Ordering::SeqCst);
    }
}
