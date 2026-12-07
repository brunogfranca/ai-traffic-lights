#![cfg(unix)]
use aitl_core::{Message, Workspace};
use aitl_sources::hook::{send, Endpoint};
use aitl_sources::hub::{start, SourcesConfig};
use aitl_sources::wire::{encode, HookLine, HookState};
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn hub_forwards_listener_messages_to_core_channel() {
    let dir = std::env::temp_dir().join(format!("aitl-hub-{}", std::process::id()));
    let ep = Endpoint::UnixPath(dir.join("hook.sock"));
    let (tx, rx) = mpsc::channel();
    let hub = start(SourcesConfig { herdr_enabled: false, wsl_distros: vec![], endpoint: Some(ep.clone()) }, tx).unwrap();
    let line = encode(&HookLine { v: 1, state: HookState::Done, session_id: "h1".into(), cwd: "/x/proj".into(), herdr_pane: None, hc_terminal: None });
    assert!(send(&ep, &line, Duration::from_millis(500)));
    let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
    assert_eq!((ev.session_id.as_str(), ev.project.as_str()), ("h1", "proj"));
    hub.set_herdr_enabled(false);
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), Message::WorkspaceDisconnected(Workspace::Herdr));
    hub.stop();
}
