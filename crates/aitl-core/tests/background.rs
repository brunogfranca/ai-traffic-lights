//! Claude ending its reply with a background task still running
//! (`HookKind::Background`) stays Working, and is Done only if Claude hasn't
//! picked up again after `BACKGROUND_GRACE_MS`.

mod common;
use aitl_core::*;
use common::*;

fn background(id: &str) -> Message {
    Message::Hook(HookEvent { session_id: id.into(), project: "proj".into(), kind: HookKind::Background, workspaces: vec![], tool: None })
}

fn status_of(core: &Core, id: &str) -> Option<Status> {
    core.view().rows.iter().find(|r| r.key.id == id).map(|r| r.status)
}

fn alerts(effects: &[Effect]) -> Vec<Status> {
    effects.iter().filter_map(|e| if let Effect::Alert(s) = e { Some(*s) } else { None }).collect()
}

#[test]
fn a_short_background_wait_stays_working() {
    let mut core = Core::new(Config::default());
    core.update(hook("s", "proj", Status::Working, None), 0);
    let fx = core.update(background("s"), 1_000);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), Some(Status::Working));
    // The timer ends and Claude picks up again on its own.
    core.update(hook("s", "proj", Status::Working, None), 11_000);
    core.update(hook("s", "proj", Status::Done, None), 15_000);
    let fx = core.update(Message::Tick, 1_000 + BACKGROUND_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty(), "already done: no second Done");
    assert_eq!(status_of(&core, "s"), Some(Status::Done));
}

#[test]
fn still_waiting_after_the_grace_is_done() {
    let mut core = Core::new(Config::default());
    core.update(hook("s", "proj", Status::Working, None), 0);
    let fx = core.update(background("s"), 1_000);
    assert!(fx.contains(&Effect::WakeAt(1_000 + BACKGROUND_GRACE_MS)), "{fx:?}");
    let fx = core.update(Message::Tick, 1_000 + BACKGROUND_GRACE_MS);
    assert_eq!(alerts(&fx), vec![Status::Done]);
    assert_eq!(status_of(&core, "s"), Some(Status::Done));
}

#[test]
fn a_new_prompt_or_question_cancels_the_pending_done() {
    let mut core = Core::new(Config::default());
    core.update(background("s"), 0);
    core.update(hook("s", "proj", Status::Working, None), 5_000);
    let fx = core.update(Message::Tick, BACKGROUND_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), Some(Status::Working));

    core.update(background("t"), 0);
    core.update(hook("t", "proj", Status::Blocked, None), 5_000);
    let fx = core.update(Message::Tick, BACKGROUND_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "t"), Some(Status::Blocked), "still needs you, not Done");
}

#[test]
fn stopping_again_with_tasks_running_restarts_the_wait() {
    let mut core = Core::new(Config::default());
    core.update(background("s"), 0);
    core.update(hook("s", "proj", Status::Working, None), 30_000);
    core.update(background("s"), 40_000);
    let fx = core.update(Message::Tick, BACKGROUND_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty(), "the first wait was cancelled");
    let fx = core.update(Message::Tick, 40_000 + BACKGROUND_GRACE_MS);
    assert_eq!(alerts(&fx), vec![Status::Done]);
}

#[test]
fn ending_the_session_drops_the_pending_done() {
    let mut core = Core::new(Config::default());
    core.update(background("s"), 0);
    core.update(Message::Hook(HookEvent { session_id: "s".into(), project: "proj".into(), kind: HookKind::End, workspaces: vec![], tool: None }), 1_000);
    let fx = core.update(Message::Tick, BACKGROUND_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), None);
}
