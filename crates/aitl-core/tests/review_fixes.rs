mod common;

use aitl_core::*;
use common::*;

#[test]
fn early_tick_rerequests_wake() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "a", Status::Done, None), 0);
    let fx = c.update(Message::Tick, 399);
    assert!(fx.contains(&Effect::WakeAt(400)), "{fx:?}");
}

#[test]
fn early_tick_rerequests_expiry_wake() {
    let mut c = Core::new(Config::default());
    c.update(hook("w", "wrk", Status::Working, None), 0);
    let fx = c.update(Message::Tick, 600_000);
    assert!(fx.contains(&Effect::WakeAt(600_001)), "{fx:?}");
}

#[test]
fn hook_before_snapshot_is_removed_when_herdr_confirms_pane() {
    let mut c = Core::new(herdr_on());
    c.update(hook("s1", "proj", Status::Blocked, Some("p1")), 0);
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Blocked)]),
        10,
    );
    assert_eq!(names(&c), vec!["ws-p1"]);
}

#[test]
fn hooks_during_disconnect_are_removed_on_reconnect() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Working)),
        0,
    );
    c.update(Message::WorkspaceDisconnected(Workspace::Herdr), 5);
    c.update(hook("s1", "proj", Status::Done, Some("p1")), 10);
    assert_eq!(
        names(&c),
        vec!["proj"],
        "while Herdr is away the hook is the only source"
    );
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Done)),
        20,
    );
    assert_eq!(names(&c), vec!["ws-p1"]);
}

#[test]
fn dropped_hook_removes_existing_claude_row_for_that_session() {
    let mut c = Core::new(herdr_on());
    c.update(hook("s1", "proj", Status::Working, Some("p1")), 0);
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Working)]),
        10,
    );
    c.update(hook("s1", "proj", Status::Done, Some("p1")), 20);
    assert_eq!(names(&c), vec!["ws-p1"]);
}

#[test]
fn tied_timestamps_sort_by_key_and_headline_is_stable() {
    let mut c = Core::new(herdr_on());
    let panes: Vec<HerdrPane> = (0..12)
        .rev()
        .map(|i| pane(&format!("p{i:02}"), Some("claude"), HerdrStatus::Done))
        .collect();
    c.update(Message::WorkspaceSnapshot(Workspace::Herdr, panes), 0);
    let expected: Vec<String> = (0..12).map(|i| format!("ws-p{i:02}")).collect();
    assert_eq!(names(&c), expected);
    assert_eq!(
        c.view().headline,
        Headline::YourMove {
            name: "ws-p00".into()
        }
    );
}
