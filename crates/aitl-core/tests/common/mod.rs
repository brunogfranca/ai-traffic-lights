//! Message builders shared by the integration tests.
#![allow(dead_code)]

use aitl_core::*;

pub fn hook(id: &str, project: &str, st: Status, pane: Option<&str>) -> Message {
    Message::Hook(HookEvent {
        session_id: id.into(),
        project: project.into(),
        kind: HookKind::Status(st),
        workspaces: pane.map(|p| vec![(Workspace::Herdr, p.to_string())]).unwrap_or_default(),
        tool: None,
    })
}

pub fn end(id: &str) -> Message {
    Message::Hook(HookEvent {
        session_id: id.into(),
        project: String::new(),
        kind: HookKind::End,
        workspaces: vec![],
        tool: None,
    })
}

pub fn pane(id: &str, agent: Option<&str>, status: HerdrStatus) -> HerdrPane {
    HerdrPane {
        pane_id: id.into(),
        name: format!("ws-{id}"),
        agent: agent.map(String::from),
        status,
    }
}

pub fn herdr_on() -> Config {
    Config {
        herdr_enabled: true,
        ..Config::default()
    }
}

pub fn names(core: &Core) -> Vec<String> {
    core.view().rows.into_iter().map(|r| r.name).collect()
}
