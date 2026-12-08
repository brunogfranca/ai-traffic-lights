mod common;

use aitl_core::*;
use common::*;

#[test]
fn hook_creates_session_with_project_name() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "ibe-back", Status::Working, None), 0);
    let rows = c.view().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "ibe-back");
    assert_eq!(rows[0].status, Status::Working);
    assert_eq!(rows[0].agent, "claude");
    assert_eq!(
        rows[0].key,
        SessionKey {
            source: Source::Claude,
            id: "s1".into()
        }
    );
}

#[test]
fn empty_project_name_falls_back() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "", Status::Working, None), 0);
    assert_eq!(names(&c), vec!["Claude session"]);
}

#[test]
fn end_removes_session_and_unknown_end_is_noop() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "a", Status::Working, None), 0);
    c.update(end("s1"), 10);
    assert!(c.view().rows.is_empty());
    assert_eq!(c.update(end("nope"), 20), vec![]);
}

#[test]
fn hook_inside_herdr_pane_dropped_when_herdr_enabled_and_pane_has_agent() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Working)]),
        0,
    );
    c.update(hook("s1", "a", Status::Blocked, Some("p1")), 10);
    let rows = c.view().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key.source, Source::Herdr);
}

#[test]
fn hook_kept_when_herdr_disabled() {
    let mut c = Core::new(Config::default());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Working)]),
        0,
    );
    c.update(hook("s1", "a", Status::Working, Some("p1")), 10);
    assert_eq!(c.view().rows.len(), 2);
}

#[test]
fn hook_kept_when_pane_unknown_to_herdr() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Working)]),
        0,
    );
    c.update(hook("s1", "a", Status::Working, Some("p9")), 10);
    assert_eq!(c.view().rows.len(), 2);
}

#[test]
fn hook_kept_when_pane_has_no_agent() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", None, HerdrStatus::Idle)]),
        0,
    );
    c.update(hook("s1", "a", Status::Working, Some("p1")), 10);
    let rows = c.view().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key.source, Source::Claude);
}

#[test]
fn herdr_idle_removes_and_unknown_ignored() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Working)),
        0,
    );
    assert_eq!(c.view().rows[0].status, Status::Working);
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Unknown)),
        10,
    );
    assert_eq!(c.view().rows[0].status, Status::Working);
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Idle)),
        20,
    );
    assert!(c.view().rows.is_empty());
}

#[test]
fn herdr_event_for_unknown_pane_with_no_agent_is_noop() {
    let mut c = Core::new(herdr_on());
    c.update(Message::Tick, 0); // first update may announce the initial state
    assert_eq!(
        c.update(Message::WorkspaceEvent(Workspace::Herdr, pane("p5", None, HerdrStatus::Idle)), 10),
        vec![]
    );
}

#[test]
fn snapshot_repeating_status_keeps_since() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Blocked)]),
        100,
    );
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Blocked)]),
        9_000,
    );
    assert_eq!(c.view().rows[0].since_ms, 100);
}

#[test]
fn snapshot_drops_missing_panes() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![
            pane("p1", Some("claude"), HerdrStatus::Working),
            pane("p2", Some("claude"), HerdrStatus::Done),
        ]),
        0,
    );
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p2", Some("claude"), HerdrStatus::Done)]),
        10,
    );
    assert_eq!(names(&c), vec!["ws-p2"]);
}

#[test]
fn disconnect_removes_only_herdr_sessions() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Working)),
        0,
    );
    c.update(hook("s1", "plain", Status::Working, None), 5);
    c.update(Message::WorkspaceDisconnected(Workspace::Herdr), 10);
    assert_eq!(names(&c), vec!["plain"]);
}

#[test]
fn rows_sorted_by_urgency_then_age() {
    let mut c = Core::new(Config::default());
    c.update(hook("a", "a", Status::Working, None), 0);
    c.update(hook("b", "b", Status::Done, None), 1);
    c.update(hook("c", "c", Status::Blocked, None), 2);
    c.update(hook("d", "d", Status::Done, None), 3);
    assert_eq!(names(&c), vec!["c", "b", "d", "a"]);
}
