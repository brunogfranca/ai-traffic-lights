//! A permission question (`HookKind::Ask`) means "Needs you" only if it's still
//! open after `ASK_GRACE_MS`: the Claude app answers some by itself at once.

mod common;
use aitl_core::*;
use common::*;

fn ask(id: &str, project: &str) -> Message {
    ask_tool(id, project, None)
}

fn ask_tool(id: &str, project: &str, tool: Option<&str>) -> Message {
    Message::Hook(HookEvent { session_id: id.into(), project: project.into(), kind: HookKind::Ask, workspaces: vec![], tool: tool.map(String::from) })
}

/// A finished tool (`PostToolUse`): Working, about `tool`.
fn used(id: &str, tool: &str) -> Message {
    Message::Hook(HookEvent { session_id: id.into(), project: "proj".into(), kind: HookKind::Status(Status::Working), workspaces: vec![], tool: Some(tool.into()) })
}

fn status_of(core: &Core, id: &str) -> Option<Status> {
    core.view().rows.iter().find(|r| r.key.id == id).map(|r| r.status)
}

fn alerts(effects: &[Effect]) -> Vec<Status> {
    effects.iter().filter_map(|e| if let Effect::Alert(s) = e { Some(*s) } else { None }).collect()
}

#[test]
fn a_question_answered_at_once_never_shows() {
    let mut core = Core::new(Config::default());
    core.update(hook("s", "proj", Status::Working, None), 0);
    let fx = core.update(ask("s", "proj"), 100);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), Some(Status::Working));
    core.update(hook("s", "proj", Status::Working, None), 300);
    let fx = core.update(Message::Tick, 100 + ASK_GRACE_MS + 10);
    assert!(alerts(&fx).is_empty(), "answered: nothing to announce");
    assert_eq!(status_of(&core, "s"), Some(Status::Working));
}

#[test]
fn a_question_still_open_after_the_grace_needs_you() {
    let mut core = Core::new(Config::default());
    core.update(hook("s", "proj", Status::Working, None), 0);
    let fx = core.update(ask("s", "proj"), 100);
    assert!(fx.contains(&Effect::WakeAt(100 + ASK_GRACE_MS)), "{fx:?}");
    let fx = core.update(Message::Tick, 100 + ASK_GRACE_MS);
    assert_eq!(alerts(&fx), vec![Status::Blocked]);
    assert_eq!(status_of(&core, "s"), Some(Status::Blocked));
    let row = core.view().rows.into_iter().find(|r| r.key.id == "s").unwrap();
    assert_eq!(row.since_ms, 100, "it has needed you since it asked");
}

#[test]
fn only_its_own_tool_finishing_settles_a_question() {
    let mut core = Core::new(Config::default());
    core.update(ask_tool("s", "proj", Some("Bash")), 0);
    core.update(used("s", "Read"), 200); // a parallel subagent's tool
    let fx = core.update(Message::Tick, ASK_GRACE_MS);
    assert_eq!(alerts(&fx), vec![Status::Blocked], "a sibling's tool doesn't answer it");

    let mut core = Core::new(Config::default());
    core.update(ask_tool("s", "proj", Some("Bash")), 0);
    core.update(used("s", "Bash"), 200);
    let fx = core.update(Message::Tick, ASK_GRACE_MS);
    assert!(alerts(&fx).is_empty(), "its own tool ran: answered");
    assert_eq!(status_of(&core, "s"), Some(Status::Working));
}

#[test]
fn a_new_prompt_done_or_end_settles_a_question() {
    for settle in [hook("s", "proj", Status::Working, None), hook("s", "proj", Status::Done, None), end("s")] {
        let mut core = Core::new(Config::default());
        core.update(ask_tool("s", "proj", Some("Bash")), 0);
        core.update(settle.clone(), 200);
        let fx = core.update(Message::Tick, ASK_GRACE_MS);
        assert!(!alerts(&fx).contains(&Status::Blocked), "{settle:?}");
    }
}

#[test]
fn repeated_asks_keep_the_first_deadline() {
    let mut core = Core::new(Config::default());
    core.update(ask("s", "proj"), 0);
    core.update(ask("s", "proj"), 1000);
    core.update(Message::Tick, ASK_GRACE_MS);
    assert_eq!(status_of(&core, "s"), Some(Status::Blocked));
}

#[test]
fn an_ask_while_already_needing_you_just_refreshes() {
    let mut core = Core::new(Config::default());
    core.update(hook("s", "proj", Status::Blocked, None), 0);
    let fx = core.update(ask("s", "proj"), 50);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), Some(Status::Blocked));
}

#[test]
fn an_end_drops_a_pending_question() {
    let mut core = Core::new(Config::default());
    core.update(ask("s", "proj"), 0);
    core.update(end("s"), 10);
    let fx = core.update(Message::Tick, ASK_GRACE_MS + 1);
    assert!(alerts(&fx).is_empty());
    assert_eq!(status_of(&core, "s"), None);
}

#[test]
fn a_late_tick_still_announces_from_the_ask_time() {
    let mut core = Core::new(Config::default());
    core.update(ask("s", "proj"), 0);
    core.update(Message::Tick, ASK_GRACE_MS + 5000);
    let row = core.view().rows.into_iter().find(|r| r.key.id == "s").unwrap();
    assert_eq!((row.status, row.since_ms), (Status::Blocked, 0));
}
