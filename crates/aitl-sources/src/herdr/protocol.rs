//! Herdr socket API (protocol 22): request builders and response/event parsing.
//! Requests and replies are one JSON object per line.

use aitl_core::{HerdrPane, HerdrStatus};
use serde_json::{json, Value};

/// What a line from Herdr means to us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    AgentList(Vec<HerdrPane>),
    StatusChanged { pane_id: String, agent: Option<String>, status: HerdrStatus },
    PaneCreated { pane_id: String, name: String, agent: Option<String> },
    PaneClosed(String),
    AgentDetected { pane_id: String, agent: Option<String> },
    SubscriptionStarted,
    /// Valid JSON we don't use.
    Other,
}

pub fn request(id: &str, method: &str, params: Value) -> String {
    json!({ "id": id, "method": method, "params": params }).to_string()
}

pub fn agent_list(id: &str) -> String {
    request(id, "agent.list", json!({}))
}

/// Pane lifecycle events need no pane id, so one subscription covers all panes.
pub fn subscribe_global(id: &str) -> String {
    request(id, "events.subscribe", json!({ "subscriptions": [
        { "type": "pane.created" }, { "type": "pane.closed" }, { "type": "pane.agent_detected" }
    ]}))
}

/// Status changes need a pane id: one subscription per agent pane.
pub fn subscribe_pane(id: &str, pane_id: &str) -> String {
    request(id, "events.subscribe", json!({ "subscriptions": [
        { "type": "pane.agent_status_changed", "pane_id": pane_id }
    ]}))
}

/// `None` for invalid JSON.
pub fn parse(line: &str) -> Option<Incoming> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if let Some(result) = v.get("result") {
        return Some(match result.get("type").and_then(Value::as_str) {
            Some("agent_list") => Incoming::AgentList(
                result.get("agents").and_then(Value::as_array).map(|a| a.iter().map(pane_from).collect()).unwrap_or_default(),
            ),
            Some("subscription_started") => Incoming::SubscriptionStarted,
            _ => Incoming::Other,
        });
    }
    // Event names come as "pane.agent_status_changed" or "pane_agent_status_changed".
    let event = v.get("event").and_then(Value::as_str).unwrap_or("").replace('.', "_");
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    let pane_id = str_field(&data, "pane_id");
    Some(match event.as_str() {
        "pane_agent_status_changed" => Incoming::StatusChanged {
            pane_id: pane_id?,
            agent: str_field(&data, "agent"),
            status: status_from(data.get("agent_status")),
        },
        "pane_agent_detected" => Incoming::AgentDetected { pane_id: pane_id?, agent: str_field(&data, "agent") },
        "pane_closed" => Incoming::PaneClosed(pane_id?),
        "pane_created" => {
            let p = pane_from(data.get("pane").unwrap_or(&Value::Null));
            Incoming::PaneCreated { pane_id: p.pane_id, name: p.name, agent: p.agent }
        }
        _ => Incoming::Other,
    })
}

fn str_field(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
}

fn status_from(v: Option<&Value>) -> HerdrStatus {
    match v.and_then(Value::as_str) {
        Some("idle") => HerdrStatus::Idle,
        Some("working") => HerdrStatus::Working,
        Some("blocked") => HerdrStatus::Blocked,
        Some("done") => HerdrStatus::Done,
        _ => HerdrStatus::Unknown,
    }
}

/// Display name: `name`/`label`, else the cwd's last folder, else the terminal title, else the pane id.
/// (The title is usually the generic "Claude Code", so the folder is more useful.)
fn pane_from(a: &Value) -> HerdrPane {
    let pane_id = str_field(a, "pane_id").unwrap_or_default();
    let folder = str_field(a, "cwd").and_then(|c| c.rsplit(['/', '\\']).find(|p| !p.is_empty()).map(String::from));
    let name = str_field(a, "name")
        .or_else(|| str_field(a, "label"))
        .or(folder)
        .or_else(|| str_field(a, "terminal_title_stripped"))
        .unwrap_or_else(|| pane_id.clone());
    HerdrPane { pane_id, name, agent: str_field(a, "agent"), status: status_from(a.get("agent_status")) }
}
