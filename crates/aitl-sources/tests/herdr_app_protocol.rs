use aitl_core::HerdrStatus;
use aitl_sources::herdr_app::protocol::{machine_of, parse, qualify, to_pane, Event, Incoming, Terminal, View};
use std::collections::HashMap;

fn fx(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr_app/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn all() -> View {
    View { all_machines: true, core_id: Some("c0re-win".into()), local_core_ids: vec!["c0re-win".into()], machines: HashMap::new() }
}

fn term(address: &str, title: &str, app: Option<&str>, state: Option<&str>) -> Terminal {
    Terminal { address: address.into(), title: Some(title.into()), cwd: Some("/home/u/dev/proj".into()), live: true, app: app.map(String::from), state: state.map(String::from), turn: None, seen: None }
}

#[test]
fn parses_snapshot_fixture() {
    let Some(Incoming::Snapshot(ts)) = parse(&fx("snapshot.json")) else { panic!() };
    let t = &ts[0];
    assert_eq!((t.address.as_str(), t.title.as_deref(), t.app.as_deref(), t.state.as_deref()), ("t5", Some("Claude Light Project"), Some("claude-code"), Some("working")));
    assert!(t.live);
}

#[test]
fn parses_status_events_from_fixtures() {
    let Some(Incoming::Event(Event::Status { address, app, state })) = parse(&fx("event_status_remote_done.json")) else { panic!() };
    assert_eq!((address.as_str(), app.as_deref(), state.as_str()), ("macbook/t1c", Some("claude-code"), "done"));
    assert!(matches!(parse(&fx("event_title_remote.json")), Some(Incoming::Event(Event::Title { title, .. })) if title == "Herdr test"));
    assert!(matches!(parse(&fx("event_created_remote.json")), Some(Incoming::Event(Event::Created(t))) if t.address == "macbook/t1c"));
    assert!(matches!(parse(&fx("heartbeat.json")), Some(Incoming::Heartbeat)));
}

#[test]
fn parses_status_and_machines_replies() {
    assert_eq!(parse(&fx("server_status_wsl.json")), Some(Incoming::Status { core_id: "c0re0000000000000000000000000ws1".into(), core_name: "orgrimmar".into() }));
    let Some(Incoming::Machines(m)) = parse(&fx("machine_list.json")) else { panic!() };
    assert!(m.contains(&("c0re0000000000000000000000000ws1".to_string(), "wsl-ubuntu".to_string())));
}

#[test]
fn unknown_event_types_are_other() {
    assert!(matches!(parse(r#"{"jsonrpc":"2.0","method":"event","params":{"type":"size","terminal":"t5","data":{}}}"#), Some(Incoming::Event(Event::Other))));
    assert!(matches!(parse(r#"{"jsonrpc":"2.0","method":"brand_new","params":{}}"#), Some(Incoming::Other)));
    assert_eq!(parse("{"), None);
}

#[test]
fn lost_finished_and_removed_end_a_terminal() {
    for ty in ["lost", "finished", "removed"] {
        let line = format!(r#"{{"jsonrpc":"2.0","method":"event","params":{{"type":"{ty}","terminal":"macbook/t4","data":{{}}}}}}"#);
        assert_eq!(parse(&line), Some(Incoming::Event(Event::Gone("macbook/t4".into()))), "{ty}");
    }
}

#[test]
fn discover_checks_protocol_generation() {
    assert_eq!(parse(r#"{"jsonrpc":"2.0","id":1,"result":{"openrpc":"1.3.2","info":{"description":"x. Protocol generation 1. y"}}}"#), Some(Incoming::Discover { generation_ok: true }));
    assert_eq!(parse(r#"{"jsonrpc":"2.0","id":1,"result":{"openrpc":"1.3.2","info":{"description":"Protocol generation 2."}}}"#), Some(Incoming::Discover { generation_ok: false }));
}

#[test]
fn to_pane_maps_states() {
    let s = |st: Option<&str>| to_pane(&term("t5", "Proj", Some("claude-code"), st), &all()).map(|p| (p.agent.is_some(), p.status));
    assert_eq!(s(Some("working")), Some((true, HerdrStatus::Working)));
    assert_eq!(s(Some("blocked")), Some((true, HerdrStatus::Blocked)));
    assert_eq!(s(Some("done")), Some((true, HerdrStatus::Done)));
    assert_eq!(s(Some("error")), Some((true, HerdrStatus::Done)));
    assert_eq!(s(Some("idle")), Some((false, HerdrStatus::Idle)));
    assert_eq!(s(Some("clear")), Some((false, HerdrStatus::Idle)), "clear ends the session");
    assert_eq!(s(None), Some((false, HerdrStatus::Idle)));
    let mut finished = term("t5", "Proj", Some("claude-code"), Some("working"));
    finished.live = false;
    assert_eq!(to_pane(&finished, &all()).map(|p| p.agent.is_some()), Some(false));
    assert_eq!(to_pane(&term("t5", "Proj", None, Some("working")), &all()).map(|p| p.agent.is_some()), Some(false), "no app, no session");
}

#[test]
fn to_pane_names_remote_machines_and_skips_generic_titles() {
    let p = to_pane(&term("macbook/t5", "ajenda-mobile-app-test", Some("claude-code"), Some("done")), &all()).unwrap();
    assert_eq!((p.pane_id.as_str(), p.name.as_str()), ("macbook/t5", "macbook · ajenda-mobile-app-test"));
    let g = to_pane(&term("t6", "✳ Claude Code", Some("claude-code"), Some("working")), &all()).unwrap();
    assert_eq!(g.name, "proj", "generic Claude title falls back to the folder");
}

#[test]
fn this_computer_only_keeps_local_and_own_wsl_machines() {
    let mut machines = HashMap::new();
    machines.insert("wsl-ubuntu".to_string(), "c0re-wsl".to_string());
    machines.insert("macbook".to_string(), "c0re-mac".to_string());
    let view = View { all_machines: false, core_id: Some("c0re-win".into()), local_core_ids: vec!["c0re-win".into(), "c0re-wsl".into()], machines };
    let keep = |a: &str| to_pane(&term(a, "x", Some("claude-code"), Some("done")), &view).is_some();
    assert!(keep("t5"), "local terminal");
    assert!(keep("wsl-ubuntu/t5"), "this PC's WSL");
    assert!(!keep("macbook/t5"), "other machine hidden");
}

#[test]
fn machine_of_splits_addresses() {
    assert_eq!(machine_of("macbook/t5"), Some("macbook"));
    assert_eq!(machine_of("t5"), None);
}

#[test]
fn qualify_maps_wsl_core_to_machine_name() {
    let mut machines = HashMap::new();
    machines.insert("wsl-ubuntu".to_string(), "c0re-wsl".to_string());
    let view = View { all_machines: true, core_id: Some("c0re-win".into()), local_core_ids: vec![], machines };
    assert_eq!(qualify(&view, "c0re-win", "t5"), Some("t5".to_string()), "the app's own core");
    assert_eq!(qualify(&view, "c0re-wsl", "t5"), Some("wsl-ubuntu/t5".to_string()), "a machine it aggregates");
    assert_eq!(qualify(&view, "c0re-unknown", "t5"), None);
}

#[test]
fn done_and_seen_in_herdr_has_no_session() {
    let mut t = term("t5", "Proj", Some("claude-code"), Some("done"));
    t.turn = Some(3);
    t.seen = Some(3);
    assert_eq!(to_pane(&t, &all()).map(|p| p.agent.is_some()), Some(false), "already seen in the Herdr app");
    t.seen = Some(2);
    assert_eq!(to_pane(&t, &all()).map(|p| (p.agent.is_some(), p.status)), Some((true, HerdrStatus::Done)), "finished, not seen yet");
    let mut working = term("t5", "Proj", Some("claude-code"), Some("working"));
    working.turn = Some(3);
    working.seen = Some(3);
    assert_eq!(to_pane(&working, &all()).map(|p| p.status), Some(HerdrStatus::Working), "seen only matters once done");
}

#[test]
fn parses_turn_and_seen_events() {
    assert_eq!(parse(&fx("event_turn_remote.json")), Some(Incoming::Event(Event::Turn { address: "macbook/t1c".into(), turn: 1 })));
    assert_eq!(parse(&fx("event_labels_remote.json")), Some(Incoming::Event(Event::Seen { address: "macbook/t1c".into(), seen: 2 })));
}
