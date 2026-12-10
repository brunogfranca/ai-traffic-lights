#![cfg(windows)]
use aitl_core::Message;
use aitl_sources::hook::{send, Endpoint};
use aitl_sources::listener::spawn_listener;
use aitl_sources::wire::{encode, HookLine, HookState};
use std::sync::mpsc;
use std::time::Duration;

fn line(id: &str) -> String {
    encode(&HookLine { v: 1, state: HookState::Done, session_id: id.into(), cwd: "C:\\x\\p".into(), herdr_pane: None, hc_terminal: None, tool: None })
}

#[test]
fn named_pipe_round_trip_and_burst() {
    let ep = Endpoint::WindowsPipe(format!("aitl-test-{}", std::process::id()));
    let (tx, rx) = mpsc::channel();
    let _h = spawn_listener(ep.clone(), tx).unwrap();
    let threads: Vec<_> = (0..50).map(|i| {
        let ep = ep.clone();
        std::thread::spawn(move || send(&ep, &line(&format!("p{i}")), Duration::from_millis(2000)))
    }).collect();
    assert!(threads.into_iter().all(|t| t.join().unwrap()));
    let got = (0..50).filter(|_| matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Message::Hook(_)))).count();
    assert_eq!(got, 50);
}
