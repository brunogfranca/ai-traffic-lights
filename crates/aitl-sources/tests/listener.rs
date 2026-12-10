#![cfg(unix)]
use aitl_core::Message;
use aitl_sources::hook::{send, Endpoint};
use aitl_sources::listener::{spawn_listener, spawn_listener_with};
use aitl_sources::wire::{encode, HookLine, HookState};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

fn sock(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aitl-listener-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("hook.sock")
}

fn line(id: &str) -> String {
    encode(&HookLine { v: 1, state: HookState::Working, session_id: id.into(), cwd: "/x/p".into(), herdr_pane: None, hc_terminal: None, tool: None })
}

#[test]
fn hook_line_becomes_message() {
    let path = sock("one");
    let (tx, rx) = mpsc::channel();
    let _h = spawn_listener(Endpoint::UnixPath(path.clone()), tx).unwrap();
    assert!(send(&Endpoint::UnixPath(path), &line("s1"), Duration::from_millis(300)));
    let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
    assert_eq!(ev.session_id, "s1");
}

#[test]
fn burst_of_50_concurrent_senders_all_arrive() {
    let path = sock("burst");
    let (tx, rx) = mpsc::channel();
    let _h = spawn_listener(Endpoint::UnixPath(path.clone()), tx).unwrap();
    let threads: Vec<_> = (0..50).map(|i| {
        let p = path.clone();
        std::thread::spawn(move || send(&Endpoint::UnixPath(p), &line(&format!("b{i}")), Duration::from_millis(1000)))
    }).collect();
    assert!(threads.into_iter().all(|t| t.join().unwrap()));
    let got = (0..50).filter(|_| rx.recv_timeout(Duration::from_secs(2)).is_ok()).count();
    assert_eq!(got, 50);
}

#[test]
fn garbage_and_oversized_lines_are_skipped_without_blocking() {
    let path = sock("garbage");
    let (tx, rx) = mpsc::channel();
    let h = spawn_listener(Endpoint::UnixPath(path.clone()), tx).unwrap();
    let mut s = std::os::unix::net::UnixStream::connect(&path).unwrap();
    s.write_all(b"{\n").unwrap();
    s.write_all(&vec![b'a'; 1_000_000]).unwrap();
    s.write_all(b"\n").unwrap();
    s.write_all(format!("{}\n", line("ok")).as_bytes()).unwrap();
    drop(s);
    let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
    assert_eq!(ev.session_id, "ok");
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    assert_eq!(h.bad_lines.load(Ordering::SeqCst), 2);
}

#[test]
fn stale_socket_file_is_replaced() {
    let path = sock("stale");
    std::fs::write(&path, b"").unwrap();
    let (tx, rx) = mpsc::channel();
    let _h = spawn_listener(Endpoint::UnixPath(path.clone()), tx).unwrap();
    assert!(send(&Endpoint::UnixPath(path), &line("s2"), Duration::from_millis(300)));
    assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
}

#[test]
fn listener_applies_the_hook_converter() {
    let path = sock("convert");
    let (tx, rx) = mpsc::channel();
    let convert = std::sync::Arc::new(|l: HookLine| aitl_sources::wire::to_message(l, |t| Some(format!("wsl-ubuntu/{t}"))));
    let _h = spawn_listener_with(Endpoint::UnixPath(path.clone()), tx, convert).unwrap();
    let line = encode(&HookLine { v: 1, state: HookState::Working, session_id: "c1".into(), cwd: "/x".into(), herdr_pane: None, hc_terminal: Some("t5".into()), tool: None });
    assert!(send(&Endpoint::UnixPath(path), &line, Duration::from_millis(300)));
    let Message::Hook(ev) = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
    assert_eq!(ev.workspaces, vec![(aitl_core::Workspace::HerdrApp, "wsl-ubuntu/t5".to_string())]);
}
