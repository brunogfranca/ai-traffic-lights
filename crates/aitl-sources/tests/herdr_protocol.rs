use aitl_core::HerdrStatus;
use aitl_sources::herdr::protocol::{parse, subscribe_pane, Incoming};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn parses_agent_list_fixture() {
    let Some(Incoming::AgentList(panes)) = parse(&fixture("agent_list.json")) else { panic!() };
    assert_eq!(panes.len(), 1);
    let p = &panes[0];
    assert_eq!((p.pane_id.as_str(), p.agent.as_deref(), p.status), ("w5:p1", Some("claude"), HerdrStatus::Idle));
    assert_eq!(p.name, "demo-project", "falls back to the cwd's last folder");
}

#[test]
fn parses_status_changed_fixture() {
    let Some(Incoming::StatusChanged { pane_id, agent, status }) = parse(&fixture("status_done.json")) else { panic!() };
    assert_eq!((pane_id.as_str(), agent.as_deref(), status), ("w5:p1", Some("claude"), HerdrStatus::Done));
}

#[test]
fn parses_lifecycle_events() {
    assert_eq!(parse(&fixture("agent_detected.json")), Some(Incoming::AgentDetected { pane_id: "w5:p2".into(), agent: Some("claude".into()) }));
    assert_eq!(parse(&fixture("pane_closed.json")), Some(Incoming::PaneClosed("w5:p1".into())));
    assert_eq!(parse(&fixture("subscription_started.json")), Some(Incoming::SubscriptionStarted));
}

#[test]
fn unknown_and_garbage_lines_are_other_or_none() {
    assert_eq!(parse(r#"{"event":"tab_focused","data":{}}"#), Some(Incoming::Other));
    assert_eq!(parse("{"), None);
}

#[test]
fn subscribe_pane_request_shape() {
    let v: serde_json::Value = serde_json::from_str(&subscribe_pane("7", "w5:p1")).unwrap();
    assert_eq!(v["method"], "events.subscribe");
    assert_eq!(v["params"]["subscriptions"][0]["type"], "pane.agent_status_changed");
    assert_eq!(v["params"]["subscriptions"][0]["pane_id"], "w5:p1");
}
