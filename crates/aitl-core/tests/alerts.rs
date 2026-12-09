//! Sound alerts: the core says when a session starts needing you or finishes.
mod common;

use aitl_core::*;
use common::*;

fn alerts(fx: &[Effect]) -> Vec<Status> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Alert(s) => Some(*s),
            _ => None,
        })
        .collect()
}

#[test]
fn entering_blocked_or_done_alerts_once() {
    let mut c = Core::new(Config::default());
    assert_eq!(alerts(&c.update(hook("a", "proj", Status::Blocked, None), 0)), vec![Status::Blocked]);
    assert_eq!(alerts(&c.update(hook("a", "proj", Status::Done, None), 10)), vec![Status::Done]);
    assert!(alerts(&c.update(Message::Tick, 20)).is_empty(), "a tick doesn't repeat it");
}

#[test]
fn working_never_alerts() {
    let mut c = Core::new(Config::default());
    assert!(alerts(&c.update(hook("a", "proj", Status::Working, None), 0)).is_empty());
}

#[test]
fn second_session_alerts_again() {
    let mut c = Core::new(Config::default());
    c.update(hook("a", "one", Status::Done, None), 0);
    assert_eq!(alerts(&c.update(hook("b", "two", Status::Done, None), 10)), vec![Status::Done]);
}

#[test]
fn same_status_again_does_not_alert() {
    let mut c = Core::new(Config::default());
    c.update(hook("a", "proj", Status::Blocked, None), 0);
    assert!(alerts(&c.update(hook("a", "proj", Status::Blocked, None), 10)).is_empty());
}

#[test]
fn alerts_even_when_light_mode_is_off() {
    let config = Config { light: LightConfig { done: LightMode::Off, ..LightConfig::default() }, ..Config::default() };
    let mut c = Core::new(config);
    assert_eq!(alerts(&c.update(hook("a", "proj", Status::Done, None), 0)), vec![Status::Done], "sound doesn't need the light");
}

#[test]
fn snapshot_does_not_alert() {
    // A Herdr resync re-sends panes it already reported: nothing new, no sound.
    let mut c = Core::new(herdr_on());
    let snap = || Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("w1:p1", Some("claude"), HerdrStatus::Done)]);
    c.update(snap(), 0);
    assert!(alerts(&c.update(snap(), 10)).is_empty());
}
