#![cfg(unix)]
mod common;
use aitl_core::{Message, Workspace};
use aitl_sources::hook::{send, Endpoint};
use aitl_sources::hub::{start, Machines, SourcesConfig};
use aitl_sources::wire::{encode, HookLine, HookState};
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn hub_forwards_listener_messages_to_core_channel() {
    let dir = std::env::temp_dir().join(format!("aitl-hub-{}", std::process::id()));
    let ep = Endpoint::UnixPath(dir.join("hook.sock"));
    let (tx, rx) = mpsc::channel();
    let hub = start(SourcesConfig { herdr_enabled: false, herdr_app_enabled: false, herdr_app_machines: Machines::All, wsl_distros: vec![], endpoint: Some(ep.clone()) }, tx).unwrap();
    let line = encode(&HookLine { v: 1, state: HookState::Done, session_id: "h1".into(), cwd: "/x/proj".into(), herdr_pane: None, hc_terminal: None, tool: None });
    assert!(send(&ep, &line, Duration::from_millis(500)));
    let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
    assert_eq!((ev.session_id.as_str(), ev.project.as_str()), ("h1", "proj"));
    hub.set_herdr_enabled(false);
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), Message::WorkspaceDisconnected(Workspace::Herdr));
    hub.stop();
}

#[test]
fn hub_starts_herdr_app_source_and_forwards_snapshot() {
    let core_path = common::hc_sock("hub");
    let _core = common::FakeCore::start(core_path.clone(), 1);
    std::env::set_var("HC_SOCKET", &core_path);
    let dir = std::env::temp_dir().join(format!("aitl-hub-app-{}", std::process::id()));
    let ep = Endpoint::UnixPath(dir.join("hook.sock"));
    let (tx, rx) = mpsc::channel();
    let hub = start(SourcesConfig { herdr_enabled: false, herdr_app_enabled: true, herdr_app_machines: Machines::All, wsl_distros: vec![], endpoint: Some(ep.clone()) }, tx).unwrap();
    let got = loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::WorkspaceSnapshot(aitl_core::Workspace::HerdrApp, panes) => break panes,
            _ => continue,
        }
    };
    assert_eq!(got[0].pane_id, "t5");
    // A native hook from Herdr app terminal t5 is matched to that terminal.
    let line = encode(&HookLine { v: 1, state: HookState::Working, session_id: "n1".into(), cwd: "/x".into(), herdr_pane: None, hc_terminal: Some("t5".into()), tool: None });
    assert!(send(&ep, &line, Duration::from_millis(500)));
    let ev = loop {
        if let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).expect("hook") { break ev; }
    };
    assert_eq!(ev.workspaces, vec![(aitl_core::Workspace::HerdrApp, "t5".to_string())]);
    // Turning it off while also changing the machine filter: whatever the
    // session still sends, the last word for the Herdr app must be "disconnected".
    hub.set_herdr_app(false, Machines::ThisComputer);
    let mut last = None;
    while let Ok(m) = rx.recv_timeout(Duration::from_millis(1500)) {
        if matches!(m, Message::WorkspaceSnapshot(aitl_core::Workspace::HerdrApp, _) | Message::WorkspaceEvent(aitl_core::Workspace::HerdrApp, _) | Message::WorkspaceDisconnected(aitl_core::Workspace::HerdrApp)) {
            last = Some(m);
        }
    }
    assert_eq!(last, Some(Message::WorkspaceDisconnected(aitl_core::Workspace::HerdrApp)));
    hub.stop();
}
