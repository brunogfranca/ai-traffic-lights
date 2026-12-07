mod common;

use aitl_core::*;
use common::*;

fn headline(c: &Core) -> Headline {
    c.view().headline
}

#[test]
fn headline_needs_you_beats_done_and_working() {
    let mut c = Core::new(Config::default());
    c.update(hook("w", "work", Status::Working, None), 0);
    c.update(hook("d", "fin", Status::Done, None), 1);
    c.update(hook("b", "ibe-back", Status::Blocked, None), 2);
    assert_eq!(
        headline(&c),
        Headline::NeedsYou {
            name: "ibe-back".into()
        }
    );
}

#[test]
fn headline_your_move_names_newest_done() {
    let mut c = Core::new(Config::default());
    c.update(hook("d1", "older", Status::Done, None), 0);
    c.update(hook("d2", "newer", Status::Done, None), 5);
    assert_eq!(
        headline(&c),
        Headline::YourMove {
            name: "newer".into()
        }
    );
}

#[test]
fn headline_all_working_counts() {
    let mut c = Core::new(Config::default());
    c.update(hook("a", "a", Status::Working, None), 0);
    c.update(hook("b", "b", Status::Working, None), 1);
    assert_eq!(headline(&c), Headline::AllWorking { count: 2 });
}

#[test]
fn headline_all_quiet_when_empty() {
    let c = Core::new(Config::default());
    assert_eq!(headline(&c), Headline::AllQuiet);
}

#[test]
fn dismiss_all_clears_done_acks_blocked_keeps_working() {
    let mut c = Core::new(Config::default());
    c.update(hook("b", "blk", Status::Blocked, None), 0);
    c.update(hook("d", "fin", Status::Done, None), 1);
    c.update(hook("w", "wrk", Status::Working, None), 2);
    c.update(Message::DismissAll, 3);
    let rows = c.view().rows;
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].name.as_str(), rows[0].acknowledged), ("blk", true));
    assert_eq!(
        (rows[1].name.as_str(), rows[1].acknowledged),
        ("wrk", false)
    );
    assert_eq!(headline(&c), Headline::AllWorking { count: 1 });
}

#[test]
fn acknowledged_blocked_alone_gives_all_quiet() {
    let mut c = Core::new(Config::default());
    c.update(hook("b", "blk", Status::Blocked, None), 0);
    c.update(Message::DismissAll, 1);
    assert_eq!(headline(&c), Headline::AllQuiet);
}

#[test]
fn ack_resets_when_session_changes_state() {
    let mut c = Core::new(Config::default());
    c.update(hook("b", "blk", Status::Blocked, None), 0);
    c.update(Message::DismissAll, 1);
    c.update(hook("b", "blk", Status::Working, None), 2);
    c.update(hook("b", "blk", Status::Blocked, None), 3);
    assert_eq!(headline(&c), Headline::NeedsYou { name: "blk".into() });
}

#[test]
fn snapshot_repeat_keeps_acknowledgement() {
    let mut c = Core::new(herdr_on());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Blocked)]),
        0,
    );
    c.update(Message::DismissAll, 1);
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Blocked)]),
        500,
    );
    assert!(c.view().rows[0].acknowledged);
}

#[test]
fn claude_working_expires_after_ten_minutes_of_silence() {
    let mut c = Core::new(Config::default());
    c.update(hook("w", "wrk", Status::Working, None), 1_000);
    c.update(Message::Tick, 601_000);
    assert_eq!(
        c.view().rows.len(),
        1,
        "exactly 600 000 ms of silence keeps it"
    );
    c.update(Message::Tick, 601_001);
    assert!(c.view().rows.is_empty());
}

#[test]
fn done_blocked_and_herdr_sessions_never_expire() {
    let mut c = Core::new(Config::default());
    c.update(hook("d", "fin", Status::Done, None), 0);
    c.update(hook("b", "blk", Status::Blocked, None), 0);
    c.update(
        Message::WorkspaceEvent(Workspace::Herdr, pane("p1", Some("claude"), HerdrStatus::Working)),
        0,
    );
    c.update(Message::Tick, 10 * 24 * 3_600_000);
    assert_eq!(c.view().rows.len(), 3);
}

#[test]
fn wake_at_requests_next_expiry() {
    let mut c = Core::new(Config::default());
    let fx = c.update(hook("w", "wrk", Status::Working, None), 1_000);
    assert!(fx.contains(&Effect::WakeAt(601_001)), "{fx:?}");
}
