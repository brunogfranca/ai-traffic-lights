//! Runs every source and funnels their messages into one channel.

use crate::hook::{default_endpoint, Endpoint};
use crate::herdr_app::protocol::{qualify, View};
use crate::listener::{spawn_listener_with, ListenerHandle};
use crate::wire::{to_message, HookLine};
use aitl_core::{Message, Workspace};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// Which Herdr app sessions to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Machines {
    /// Every machine the Herdr app knows (default).
    All,
    /// This computer (and, on Windows, its WSL distros) only.
    ThisComputer,
}

pub struct SourcesConfig {
    pub herdr_enabled: bool,
    pub herdr_app_enabled: bool,
    pub herdr_app_machines: Machines,
    /// WSL distros to watch (Windows only; ignored elsewhere).
    pub wsl_distros: Vec<String>,
    /// Override the hook endpoint (tests); `None` uses the OS default.
    pub endpoint: Option<Endpoint>,
}

/// Running sources. Dropping it doesn't stop them; call `stop`.
pub struct Hub {
    out: Sender<Message>,
    herdr: Arc<AtomicBool>,
    herdr_app: Arc<AtomicBool>,
    view: Arc<Mutex<View>>,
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

    /// Turning the Herdr app source off removes its rows; changing `machines`
    /// re-sends its snapshot with the new filter.
    pub fn set_herdr_app(&self, on: bool, machines: Machines) {
        if let Ok(mut v) = self.view.lock() {
            v.all_machines = machines == Machines::All;
        }
        self.herdr_app.store(on, Ordering::SeqCst);
        if !on {
            let _ = self.out.send(Message::WorkspaceDisconnected(Workspace::HerdrApp));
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
    let view = Arc::new(Mutex::new(View { all_machines: cfg.herdr_app_machines == Machines::All, ..View::default() }));
    // Native hooks run in this machine's Herdr app terminals (if any): map them to the app's core.
    let v = view.clone();
    let convert = Arc::new(move |l: HookLine| {
        to_message(l, |t| {
            let v = v.lock().ok()?;
            let core = v.core_id.clone()?;
            qualify(&v, &core, t)
        })
    });
    let listener = spawn_listener_with(cfg.endpoint.unwrap_or_else(default_endpoint), out.clone(), convert)?;
    let herdr = Arc::new(AtomicBool::new(cfg.herdr_enabled));
    let herdr_app = Arc::new(AtomicBool::new(cfg.herdr_app_enabled));
    let stop = Arc::new(AtomicBool::new(false));
    let wsl = Arc::new(Mutex::new(cfg.wsl_distros));

    #[cfg(unix)]
    {
        let (out, herdr, stop) = (out.clone(), herdr.clone(), stop.clone());
        std::thread::spawn(move || native_herdr(out, herdr, stop));
    }
    #[cfg(windows)]
    {
        let (out, herdr, stop, wsl, view) = (out.clone(), herdr.clone(), stop.clone(), wsl.clone(), view.clone());
        std::thread::spawn(move || crate::wsl::supervisor::supervise_wsl(wsl, herdr, view, out, stop));
    }
    {
        let (out, flag, stop, view) = (out.clone(), herdr_app.clone(), stop.clone(), view.clone());
        std::thread::spawn(move || herdr_app_source(out, flag, view, stop));
    }
    Ok(Hub { out, herdr, herdr_app, view, stop, wsl, listener })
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
        // Same as the Herdr app source: a final "disconnected" once the session has stopped.
        let _ = out.send(Message::WorkspaceDisconnected(Workspace::Herdr));
    }
}

/// The Herdr desktop app's local herdr-core (named pipe on Windows, socket
/// elsewhere). Sessions run only while the source is enabled.
fn herdr_app_source(out: Sender<Message>, enabled: Arc<AtomicBool>, view: Arc<Mutex<View>>, stop: Arc<AtomicBool>) {
    use crate::herdr::{session::HerdrTransport, supervisor::supervise_with};
    use crate::herdr_app::{session::run_app_session, transport::{socket_path, transport_for}};
    use std::time::Duration;
    while !stop.load(Ordering::SeqCst) {
        if !enabled.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        }
        let session_stop = Arc::new(AtomicBool::new(false));
        let (ss, st, en) = (session_stop.clone(), stop.clone(), enabled.clone());
        std::thread::spawn(move || {
            while !ss.load(Ordering::SeqCst) {
                if st.load(Ordering::SeqCst) || !en.load(Ordering::SeqCst) {
                    ss.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let (sleeper, v) = (session_stop.clone(), view.clone());
        supervise_with(
            || -> Box<dyn HerdrTransport> { transport_for(&socket_path()) },
            move |t, out, stop| run_app_session(t, &v, out, stop),
            Workspace::HerdrApp,
            out.clone(),
            session_stop.clone(),
            move |d| {
                for _ in 0..(d.as_millis() / 100).max(1) {
                    if sleeper.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            },
        );
        session_stop.store(true, Ordering::SeqCst);
        // The session has fully stopped now: anything it sent after the toggle
        // is cleared by this final "disconnected".
        let _ = out.send(Message::WorkspaceDisconnected(Workspace::HerdrApp));
    }
}
