//! herdr-core messages (protocol generation 1).
//!
//! JSON-RPC 2.0, one message per line. We only call read-only methods:
//! `rpc.discover`, `server.status`, `machine.list`, `events.subscribe`.
//! Replies are recognised by their shape; events are `{"method":"event",
//! "params":{"type","terminal","data"}}`.

use aitl_core::{HerdrPane, HerdrStatus};
use serde_json::{json, Value};
use std::collections::HashMap;

/// One herdr-core terminal, reduced to what we use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    /// `t5` locally, `machine/t5` when listed by an aggregating core.
    pub address: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    /// `state: "live"` (false once finished).
    pub live: bool,
    /// `status.app` from the program's OSC 7501 report, e.g. `claude-code`.
    pub app: Option<String>,
    /// `status.state`: idle, working, done, blocked, error (or clear).
    pub state: Option<String>,
    /// Completed turns of the program in this terminal.
    pub turn: Option<u64>,
    /// The Herdr app's `herdr.seen` label: the turn the user last looked at.
    pub seen: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Created(Terminal),
    Status { address: String, app: Option<String>, state: String },
    Title { address: String, title: String },
    Turn { address: String, turn: u64 },
    /// The Herdr app recorded the user looking at this terminal up to turn `seen`.
    Seen { address: String, seen: u64 },
    /// lost, finished or removed: the terminal no longer hosts a session.
    Gone(String),
    /// Facts we don't use (turn, labels, size, foreground, doc, …).
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Snapshot(Vec<Terminal>),
    Event(Event),
    Discover { generation_ok: bool },
    Status { core_id: String, core_name: String },
    /// (core id, name) of every machine this core aggregates.
    Machines(Vec<(String, String)>),
    Heartbeat,
    /// The subscriber fell behind; a fresh snapshot follows.
    Missed,
    Other,
}

/// What the user wants to see, and how to tell local machines apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// "All my Herdr machines" (default) vs "This computer only".
    pub all_machines: bool,
    /// The app's own core (the one we're subscribed to).
    pub core_id: Option<String>,
    /// Core ids that count as this computer: the local core, plus this PC's WSL distros.
    pub local_core_ids: Vec<String>,
    /// Machine name -> its core id (from `machine.list`).
    pub machines: HashMap<String, String>,
}

pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

/// `None` for invalid JSON.
pub fn parse(line: &str) -> Option<Incoming> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if let Some(r) = v.get("result") {
        return Some(parse_result(r));
    }
    let params = v.get("params").cloned().unwrap_or(Value::Null);
    Some(match v.get("method").and_then(Value::as_str) {
        Some("event") => Incoming::Event(parse_event(&params)),
        Some("heartbeat") => Incoming::Heartbeat,
        Some("missed") => Incoming::Missed,
        _ => Incoming::Other,
    })
}

fn parse_result(r: &Value) -> Incoming {
    if r.get("openrpc").is_some() {
        let desc = r.pointer("/info/description").and_then(Value::as_str).unwrap_or("");
        return Incoming::Discover { generation_ok: desc.contains("Protocol generation 1.") };
    }
    if let Some(core) = r.get("core") {
        return Incoming::Status { core_id: str_of(core, "id").unwrap_or_default(), core_name: str_of(core, "name").unwrap_or_default() };
    }
    if let Some(ts) = r.get("terminals").and_then(Value::as_array) {
        return Incoming::Snapshot(ts.iter().map(terminal_from).collect());
    }
    if let Some(ms) = r.get("machines").and_then(Value::as_array) {
        let pairs = ms.iter().filter_map(|m| Some((str_of(m, "id")?, str_of(m, "name")?))).collect();
        return Incoming::Machines(pairs);
    }
    Incoming::Other
}

fn parse_event(p: &Value) -> Event {
    let address = str_of(p, "terminal");
    let data = p.get("data").cloned().unwrap_or(Value::Null);
    match (p.get("type").and_then(Value::as_str), address) {
        (Some("created"), _) => Event::Created(terminal_from(&data)),
        (Some("status"), Some(address)) => {
            let st = data.get("status").cloned().unwrap_or(Value::Null);
            Event::Status { address, app: str_of(&st, "app"), state: str_of(&st, "state").unwrap_or_else(|| "clear".into()) }
        }
        (Some("title"), Some(address)) => Event::Title { address, title: str_of(&data, "title").unwrap_or_default() },
        (Some("turn"), Some(address)) => match data.get("turn").and_then(Value::as_u64) {
            Some(turn) => Event::Turn { address, turn },
            None => Event::Other,
        },
        (Some("labels"), Some(address)) => match seen_of(&data) {
            Some(seen) => Event::Seen { address, seen },
            None => Event::Other,
        },
        (Some("lost" | "finished" | "removed"), Some(address)) => Event::Gone(address),
        _ => Event::Other,
    }
}

fn str_of(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
}

/// `labels["herdr.seen"]` as a number (labels are strings).
fn seen_of(v: &Value) -> Option<u64> {
    v.pointer("/labels/herdr.seen").and_then(Value::as_str).and_then(|s| s.parse().ok())
}

fn terminal_from(t: &Value) -> Terminal {
    let status = t.get("status").cloned().unwrap_or(Value::Null);
    Terminal {
        address: str_of(t, "address").unwrap_or_default(),
        title: str_of(t, "title"),
        cwd: str_of(t, "cwd"),
        live: t.get("state").and_then(Value::as_str).unwrap_or("live") == "live",
        app: str_of(&status, "app"),
        state: str_of(&status, "state"),
        turn: t.get("turn").and_then(Value::as_u64),
        seen: seen_of(t),
    }
}

/// The id the app's core uses for terminal `terminal` of the core `origin_core_id`:
/// `t5` for its own terminals, `machine/t5` for a machine it aggregates,
/// `None` if that core isn't known (e.g. Herdr app not running).
pub fn qualify(view: &View, origin_core_id: &str, terminal: &str) -> Option<String> {
    if view.core_id.as_deref() == Some(origin_core_id) {
        return Some(terminal.to_string());
    }
    view.machines.iter().find(|(_, id)| id.as_str() == origin_core_id).map(|(name, _)| format!("{name}/{terminal}"))
}

/// `"macbook/t5"` -> `Some("macbook")`; local addresses have no machine.
pub fn machine_of(address: &str) -> Option<&str> {
    address.split_once('/').map(|(m, _)| m)
}

/// Strips Claude's leading status symbols ("✳ ") and ignores the generic title.
fn clean_title(title: &str) -> Option<String> {
    let t = title.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
    (!t.is_empty() && t != "Claude Code").then(|| t.to_string())
}

/// The pane for the core, or `None` if `view` hides this terminal.
/// A terminal without an agent status (or idle/clear/finished) gives
/// `agent: None`, which ends any session in it.
pub fn to_pane(t: &Terminal, view: &View) -> Option<HerdrPane> {
    let machine = machine_of(&t.address);
    if let Some(m) = machine {
        let local = view.machines.get(m).is_some_and(|id| view.local_core_ids.contains(id));
        if !view.all_machines && !local {
            return None;
        }
    }
    let status = match t.state.as_deref() {
        Some("working") => HerdrStatus::Working,
        Some("blocked") => HerdrStatus::Blocked,
        Some("done" | "error") => HerdrStatus::Done,
        _ => HerdrStatus::Idle,
    };
    // Owner decision: a finished session already seen in the Herdr app counts as dismissed.
    let seen_done = status == HerdrStatus::Done && matches!((t.seen, t.turn), (Some(s), Some(n)) if s >= n);
    let has_session = t.live && t.app.is_some() && status != HerdrStatus::Idle && !seen_done;
    let base = t
        .title
        .as_deref()
        .and_then(clean_title)
        .or_else(|| t.cwd.as_deref().and_then(|c| c.rsplit(['/', '\\']).find(|p| !p.is_empty()).map(String::from)))
        .unwrap_or_else(|| t.address.clone());
    let name = match machine {
        Some(m) => format!("{m} · {base}"),
        None => base,
    };
    Some(HerdrPane {
        pane_id: t.address.clone(),
        name,
        agent: if has_session { t.app.clone() } else { None },
        status: if has_session { status } else { HerdrStatus::Idle },
    })
}
