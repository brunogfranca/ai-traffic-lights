//! One herdr-core session: discover, status, machines, then the event stream.
//!
//! The three one-off questions each use their own short connection; the
//! `events.subscribe` connection lives as long as the session. Only read-only
//! methods are called.

use super::protocol::{parse, request, to_pane, Event, Incoming, Terminal, View};
use crate::herdr::session::{HerdrTransport, SessionEnd};
use aitl_core::{HerdrPane, Message, Workspace};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;

const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// A fresh snapshot this often reconciles anything an unseen event left stale
/// (e.g. a remote machine disconnecting). Reconnecting resyncs without re-blinking.
const RESYNC: Duration = Duration::from_secs(600);

/// Sends one request on a fresh connection and returns the first reply.
fn ask(t: &mut dyn HerdrTransport, id: u64, method: &str) -> Result<Incoming, String> {
    let conn = t.open().map_err(|e| e.to_string())?;
    conn.tx.send(request(id, method, json!({}))).map_err(|e| e.to_string())?;
    loop {
        let line = conn.rx.recv_timeout(REPLY_TIMEOUT).map_err(|_| format!("no reply to {method}"))?;
        match parse(&line) {
            Some(Incoming::Heartbeat) | None => continue,
            Some(reply) => return Ok(reply),
        }
    }
}

/// Every pane the view lets through.
fn panes(terminals: &HashMap<String, Terminal>, view: &View) -> Vec<HerdrPane> {
    let mut v: Vec<HerdrPane> = terminals.values().filter_map(|t| to_pane(t, view)).collect();
    v.sort_by(|a, b| a.pane_id.cmp(&b.pane_id));
    v
}

pub fn run_app_session(t: &mut dyn HerdrTransport, view: &Mutex<View>, out: &Sender<Message>, stop: &AtomicBool) -> SessionEnd {
    run_app_session_with(t, view, out, stop, RESYNC)
}

/// `run_app_session` with a custom resync interval (tests).
pub fn run_app_session_with(t: &mut dyn HerdrTransport, view: &Mutex<View>, out: &Sender<Message>, stop: &AtomicBool, resync: Duration) -> SessionEnd {
    match ask(t, 1, "rpc.discover") {
        Ok(Incoming::Discover { generation_ok: true }) => {}
        Ok(Incoming::Discover { generation_ok: false }) => return SessionEnd::Failed("unsupported herdr-core protocol generation".into()),
        Ok(other) => return SessionEnd::Failed(format!("unexpected discover reply: {other:?}")),
        Err(e) => return SessionEnd::Failed(e),
    }
    if let Ok(Incoming::Status { core_id, .. }) = ask(t, 2, "server.status") {
        let mut v = view.lock().unwrap();
        if !v.local_core_ids.contains(&core_id) {
            v.local_core_ids.push(core_id.clone());
        }
        v.core_id = Some(core_id);
    }
    if let Ok(Incoming::Machines(pairs)) = ask(t, 3, "machine.list") {
        let mut v = view.lock().unwrap();
        for (id, name) in pairs {
            v.machines.insert(name, id);
        }
    }

    let conn = match t.open() {
        Ok(c) => c,
        Err(e) => return SessionEnd::Failed(e.to_string()),
    };
    if conn.tx.send(request(4, "events.subscribe", json!({}))).is_err() {
        return SessionEnd::Failed("subscribe connection closed".into());
    }
    let mut terminals: HashMap<String, Terminal> = HashMap::new();
    let mut got_snapshot = false;
    let mut last_view = view.lock().unwrap().clone();
    let started = std::time::Instant::now();

    loop {
        if stop.load(Ordering::SeqCst) {
            return SessionEnd::Stopped;
        }
        if got_snapshot && started.elapsed() >= resync {
            return SessionEnd::Lost; // the supervisor reconnects at once and gets a fresh snapshot
        }
        // A settings change (all machines / this computer) re-sends the whole picture.
        let current = view.lock().unwrap().clone();
        if got_snapshot && current != last_view {
            last_view = current;
            let _ = out.send(Message::WorkspaceSnapshot(Workspace::HerdrApp, panes(&terminals, &last_view)));
        }
        let line = match conn.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(l) => l,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return if got_snapshot { SessionEnd::Lost } else { SessionEnd::Failed("closed before snapshot".into()) };
            }
        };
        let changed: Option<String> = match parse(&line) {
            Some(Incoming::Snapshot(ts)) => {
                terminals = ts.into_iter().map(|t| (t.address.clone(), t)).collect();
                got_snapshot = true;
                let _ = out.send(Message::WorkspaceSnapshot(Workspace::HerdrApp, panes(&terminals, &last_view)));
                None
            }
            Some(Incoming::Event(Event::Created(t))) => {
                let a = t.address.clone();
                terminals.insert(a.clone(), t);
                Some(a)
            }
            Some(Incoming::Event(Event::Status { address, app, state })) => {
                let t = terminals.entry(address.clone()).or_insert_with(|| blank(&address));
                t.app = app;
                t.state = Some(state);
                Some(address)
            }
            Some(Incoming::Event(Event::Title { address, title })) => {
                let t = terminals.entry(address.clone()).or_insert_with(|| blank(&address));
                t.title = Some(title);
                Some(address)
            }
            Some(Incoming::Event(Event::Turn { address, turn })) => {
                let t = terminals.entry(address.clone()).or_insert_with(|| blank(&address));
                t.turn = Some(turn);
                Some(address)
            }
            Some(Incoming::Event(Event::Seen { address, seen })) => {
                let t = terminals.entry(address.clone()).or_insert_with(|| blank(&address));
                t.seen = Some(seen);
                Some(address)
            }
            Some(Incoming::Event(Event::Gone(address))) => {
                if let Some(t) = terminals.get_mut(&address) {
                    t.live = false;
                }
                Some(address)
            }
            _ => None,
        };
        if let Some(address) = changed.filter(|_| got_snapshot) {
            if let Some(pane) = terminals.get(&address).and_then(|t| to_pane(t, &last_view)) {
                let _ = out.send(Message::WorkspaceEvent(Workspace::HerdrApp, pane));
            }
            // Finished terminals are forgotten once reported.
            if terminals.get(&address).is_some_and(|t| !t.live) {
                terminals.remove(&address);
            }
        }
    }
}

fn blank(address: &str) -> Terminal {
    Terminal { address: address.to_string(), title: None, cwd: None, live: true, app: None, state: None, turn: None, seen: None }
}
