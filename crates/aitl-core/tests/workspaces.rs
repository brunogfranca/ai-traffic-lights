use aitl_core::*;

fn app_pane(id: &str, status: HerdrStatus) -> HerdrPane {
    HerdrPane { pane_id: id.into(), name: format!("app-{id}"), agent: Some("claude-code".into()), status }
}

fn hook(id: &str, st: Status, ws: Vec<(Workspace, &str)>) -> Message {
    Message::Hook(HookEvent {
        session_id: id.into(),
        project: "proj".into(),
        kind: HookKind::Status(st),
        workspaces: ws.into_iter().map(|(w, i)| (w, i.to_string())).collect(),
        tool: None,
    })
}

fn both_on() -> Config {
    Config { herdr_enabled: true, herdr_app_enabled: true, ..Config::default() }
}

fn sources(c: &Core) -> Vec<Source> {
    c.view().rows.into_iter().map(|r| r.key.source).collect()
}

#[test]
fn herdr_app_owns_hook_from_its_terminal() {
    let mut c = Core::new(both_on());
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Working)]), 0);
    c.update(hook("s1", Status::Working, vec![(Workspace::HerdrApp, "t5")]), 10);
    assert_eq!(sources(&c), vec![Source::HerdrApp]);
}

#[test]
fn hook_before_herdr_app_snapshot_is_taken_over() {
    let mut c = Core::new(both_on());
    c.update(hook("s1", Status::Blocked, vec![(Workspace::HerdrApp, "wsl-ubuntu/t5")]), 0);
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("wsl-ubuntu/t5", HerdrStatus::Blocked)]), 10);
    assert_eq!(sources(&c), vec![Source::HerdrApp]);
}

#[test]
fn either_manager_owning_the_terminal_gives_one_row() {
    let mut c = Core::new(both_on());
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Working)]), 0);
    c.update(hook("s1", Status::Working, vec![(Workspace::Herdr, "w5:p1"), (Workspace::HerdrApp, "t5")]), 10);
    assert_eq!(sources(&c), vec![Source::HerdrApp]);
}

#[test]
fn disconnect_of_one_manager_keeps_the_other() {
    let mut c = Core::new(both_on());
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Done)]), 0);
    c.update(Message::WorkspaceSnapshot(Workspace::Herdr, vec![app_pane("w5:p1", HerdrStatus::Working)]), 0);
    c.update(Message::WorkspaceDisconnected(Workspace::Herdr), 10);
    assert_eq!(sources(&c), vec![Source::HerdrApp]);
}

#[test]
fn disabled_manager_does_not_own_hooks() {
    let mut c = Core::new(Config { herdr_app_enabled: false, ..both_on() });
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Working)]), 0);
    c.update(hook("s1", Status::Working, vec![(Workspace::HerdrApp, "t5")]), 10);
    assert_eq!(c.view().rows.len(), 2, "hook kept when the Herdr app source is off");
}

#[test]
fn both_managers_reporting_the_same_session_collapse_to_one_row() {
    let mut c = Core::new(both_on());
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Working)]), 0);
    c.update(Message::WorkspaceSnapshot(Workspace::Herdr, vec![app_pane("w5:p1", HerdrStatus::Working)]), 0);
    assert_eq!(c.view().rows.len(), 2, "two managers, no link yet");
    // The hook proves both terminals host the same Claude session.
    c.update(hook("s1", Status::Working, vec![(Workspace::Herdr, "w5:p1"), (Workspace::HerdrApp, "t5")]), 10);
    assert_eq!(sources(&c), vec![Source::HerdrApp], "the Herdr app row is kept");
}

#[test]
fn dismissed_workspace_done_stays_dismissed_across_snapshots() {
    let mut c = Core::new(both_on());
    c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Done)]), 0);
    c.update(Message::Tick, 3_000);
    c.update(Message::DismissAll, 4_000);
    assert!(c.view().rows.is_empty(), "dismissed");
    // A resync or reconnect repeats the same done terminal: it must not come back or blink.
    let fx = c.update(Message::WorkspaceSnapshot(Workspace::HerdrApp, vec![app_pane("t5", HerdrStatus::Done)]), 600_000);
    assert!(c.view().rows.is_empty(), "still dismissed after a snapshot");
    assert!(!fx.iter().any(|e| matches!(e, Effect::Light(Some(_)))), "no blink: {fx:?}");
    // Working again: the session is back.
    c.update(Message::WorkspaceEvent(Workspace::HerdrApp, app_pane("t5", HerdrStatus::Working)), 700_000);
    assert_eq!(c.view().rows.len(), 1);
}
