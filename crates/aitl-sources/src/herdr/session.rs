//! One Herdr session: snapshot, subscriptions, events -> core messages.
//!
//! Connection 0 asks for the agent list; Herdr closes it after replying (one-off
//! requests get one reply). Then connection 1 carries the global pane
//! lifecycle subscription and lives as long as the session. Each agent pane
//! gets its own connection with a status subscription (Herdr requires a pane
//! id for status events).

use super::protocol::{self, Incoming};
use aitl_core::{HerdrPane, HerdrStatus, Message, Workspace};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// A line-based connection to Herdr: send request lines, receive reply/event lines.
/// The receiver ends when the connection closes.
pub struct Conn {
    pub tx: Sender<String>,
    pub rx: Receiver<String>,
}

/// Opens connections to Herdr (a Unix socket on macOS, the WSL relay on Windows).
pub trait HerdrTransport {
    fn open(&mut self) -> std::io::Result<Conn>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEnd {
    /// Herdr closed the main connection (stopped or restarted).
    Lost,
    /// `stop` was set.
    Stopped,
    /// Could not connect, or the connection closed before the agent list.
    Failed(String),
}

/// What the merged event loop receives: a line from connection N, or N closed.
enum Event {
    Line(String),
    Closed(usize),
}

/// Per-session bookkeeping.
struct State {
    names: HashMap<String, String>,
    subscribed: HashSet<String>,
    /// index = connection id; `None` once released (dropping the sender closes it).
    conns: Vec<Option<Sender<String>>>,
    /// pane id -> its status-subscription connection id
    pane_conn: HashMap<String, usize>,
    events_tx: Sender<Event>,
}

impl State {
    fn name(&self, pane_id: &str) -> String {
        self.names.get(pane_id).cloned().unwrap_or_else(|| pane_id.to_string())
    }

    /// Opens a connection with a status subscription for `pane_id`, once.
    fn subscribe(&mut self, t: &mut dyn HerdrTransport, pane_id: &str) {
        if !self.subscribed.insert(pane_id.to_string()) {
            return;
        }
        if let Ok(c) = t.open() {
            let id = self.conns.len();
            let _ = c.tx.send(protocol::subscribe_pane(&format!("pane-{id}"), pane_id));
            forward(id, c.rx, self.events_tx.clone());
            self.conns.push(Some(c.tx));
            self.pane_conn.insert(pane_id.to_string(), id);
        }
    }

    /// Closes the status connection of a pane that went away.
    fn release(&mut self, pane_id: &str) {
        self.subscribed.remove(pane_id);
        if let Some(id) = self.pane_conn.remove(pane_id) {
            if let Some(slot) = self.conns.get_mut(id) {
                *slot = None;
            }
        }
    }
}

pub fn run_session(t: &mut dyn HerdrTransport, out: &Sender<Message>, stop: &AtomicBool) -> SessionEnd {
    let (events_tx, events) = mpsc::channel::<Event>();
    let main = match t.open() {
        Ok(c) => c,
        Err(e) => return SessionEnd::Failed(e.to_string()),
    };
    forward(0, main.rx, events_tx.clone());
    if main.tx.send(protocol::agent_list("list")).is_err() {
        return SessionEnd::Failed("main connection closed".into());
    }
    let mut st = State { names: HashMap::new(), subscribed: HashSet::new(), conns: vec![Some(main.tx)], pane_conn: HashMap::new(), events_tx };
    let mut got_list = false;
    let mut main_id: Option<usize> = None; // the global subscription connection

    loop {
        if stop.load(Ordering::SeqCst) {
            return SessionEnd::Stopped;
        }
        let line = match events.recv_timeout(Duration::from_millis(100)) {
            Ok(Event::Line(l)) => l,
            Ok(Event::Closed(id)) if Some(id) == main_id => return SessionEnd::Lost,
            Ok(Event::Closed(0)) if !got_list => return SessionEnd::Failed("closed before agent list".into()),
            Ok(Event::Closed(_)) => continue, // the list connection or a pane connection
            Err(RecvTimeoutError::Disconnected) => return SessionEnd::Lost,
            Err(RecvTimeoutError::Timeout) => continue,
        };
        let Some(incoming) = protocol::parse(&line) else { continue };
        match incoming {
            Incoming::AgentList(panes) if !got_list => {
                got_list = true;
                for p in &panes {
                    st.names.insert(p.pane_id.clone(), p.name.clone());
                }
                let _ = out.send(Message::WorkspaceSnapshot(Workspace::Herdr, panes.clone()));
                match t.open() {
                    Ok(c) => {
                        let id = st.conns.len();
                        let _ = c.tx.send(protocol::subscribe_global("global"));
                        forward(id, c.rx, st.events_tx.clone());
                        st.conns.push(Some(c.tx));
                        main_id = Some(id);
                    }
                    // The snapshot already reached the core: Herdr going away now is a
                    // lost session, so the supervisor reports it gone if it stays gone.
                    Err(_) => return SessionEnd::Lost,
                }
                for p in panes.iter().filter(|p| p.agent.is_some()) {
                    st.subscribe(t, &p.pane_id);
                }
            }
            Incoming::StatusChanged { pane_id, agent, status } => {
                let name = st.name(&pane_id);
                let _ = out.send(Message::WorkspaceEvent(Workspace::Herdr, HerdrPane { pane_id, name, agent, status }));
            }
            Incoming::AgentDetected { pane_id, agent } => {
                if agent.is_some() {
                    st.subscribe(t, &pane_id);
                }
                // Unknown status tells the core whether an agent is in this pane (ownership rule).
                let name = st.name(&pane_id);
                let _ = out.send(Message::WorkspaceEvent(Workspace::Herdr, HerdrPane { pane_id, name, agent, status: HerdrStatus::Unknown }));
            }
            Incoming::PaneCreated { pane_id, name, agent } => {
                st.names.insert(pane_id.clone(), name);
                if agent.is_some() {
                    st.subscribe(t, &pane_id);
                }
            }
            Incoming::PaneClosed(pane_id) => {
                let name = st.names.remove(&pane_id).unwrap_or_else(|| pane_id.clone());
                st.release(&pane_id);
                let _ = out.send(Message::WorkspaceEvent(Workspace::Herdr, HerdrPane { pane_id, name, agent: None, status: HerdrStatus::Idle }));
            }
            Incoming::AgentList(_) | Incoming::SubscriptionStarted | Incoming::Other => {}
        }
    }
}

/// Moves lines from one connection into the merged event channel, then reports it closed.
fn forward(id: usize, rx: Receiver<String>, to: Sender<Event>) {
    std::thread::spawn(move || {
        for line in rx {
            if to.send(Event::Line(line)).is_err() {
                return;
            }
        }
        let _ = to.send(Event::Closed(id));
    });
}
