#![cfg(unix)]
use aitl_core::{HerdrStatus, Message, Workspace};
use aitl_sources::herdr::session::{HerdrTransport, SessionEnd};
use aitl_sources::herdr::supervisor::supervise_with;
use aitl_sources::herdr::unix::UnixTransport;
use aitl_sources::herdr_app::protocol::View;
use aitl_sources::herdr_app::session::{run_app_session, run_app_session_with};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod common;
use common::{hc_sock as sock, FakeCore};

fn view() -> Arc<Mutex<View>> {
    Arc::new(Mutex::new(View { all_machines: true, ..View::default() }))
}

#[test]
fn app_session_sends_snapshot_then_events() {
    let path = sock("snap");
    let _core = FakeCore::start(path.clone(), 1);
    let (out, rx) = mpsc::channel();
    let stop = AtomicBool::new(false);
    let v = view();
    std::thread::scope(|s| {
        s.spawn(|| run_app_session(&mut UnixTransport { path: path.clone() }, &v, &out, &stop));
        let Ok(Message::WorkspaceSnapshot(Workspace::HerdrApp, panes)) = rx.recv_timeout(Duration::from_secs(3)) else { panic!("snapshot") };
        assert_eq!(panes[0].pane_id, "t5");
        assert_eq!(panes[0].name, "Claude Light Project");
        let Ok(Message::WorkspaceEvent(Workspace::HerdrApp, p)) = rx.recv_timeout(Duration::from_secs(3)) else { panic!("event") };
        assert_eq!((p.pane_id.as_str(), p.status), ("t5", HerdrStatus::Done));
        stop.store(true, Ordering::SeqCst);
    });
    let v = v.lock().unwrap();
    assert!(v.local_core_ids.contains(&"c0re0000000000000000000000000ws1".to_string()), "local core id learned");
    assert_eq!(v.core_id.as_deref(), Some("c0re0000000000000000000000000ws1"), "the app's own core");
}

#[test]
fn wrong_protocol_generation_does_not_subscribe() {
    let path = sock("gen");
    let _core = FakeCore::start(path.clone(), 2);
    let (out, rx) = mpsc::channel();
    let end = run_app_session(&mut UnixTransport { path }, &view(), &out, &AtomicBool::new(false));
    assert!(matches!(end, SessionEnd::Failed(ref e) if e.contains("generation")), "{end:?}");
    assert!(rx.try_recv().is_err(), "no snapshot sent");
}

fn run_supervised(path: PathBuf, sleep: impl Fn(Duration) + Send + 'static) -> (mpsc::Receiver<Message>, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let (out, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let v = view();
    let h = std::thread::spawn(move || {
        supervise_with(
            move || Box::new(UnixTransport { path: path.clone() }) as Box<dyn HerdrTransport>,
            move |t, out, stop| run_app_session(t, &v, out, stop),
            Workspace::HerdrApp, out, s2, sleep,
        )
    });
    (rx, stop, h)
}

#[test]
fn quick_core_restart_resyncs_without_disconnect() {
    let path = sock("restart");
    let core = FakeCore::start(path.clone(), 1);
    let restarted: Arc<Mutex<Option<FakeCore>>> = Arc::new(Mutex::new(None));
    let (r2, p2) = (restarted.clone(), path.clone());
    let (rx, stop, h) = run_supervised(path, move |_| {
        let mut r = r2.lock().unwrap();
        if r.is_none() { *r = Some(FakeCore::start(p2.clone(), 1)); }
    });
    assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Message::WorkspaceSnapshot(..))));
    core.kill();
    loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::WorkspaceDisconnected(_) => panic!("no disconnect when the core is back on the next attempt"),
            Message::WorkspaceSnapshot(..) => break,
            _ => {}
        }
    }
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
}

#[test]
fn core_down_sends_workspace_disconnected() {
    let path = sock("down");
    let core = FakeCore::start(path.clone(), 1);
    let (rx, stop, h) = run_supervised(path, |_| std::thread::sleep(Duration::from_millis(20)));
    assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Message::WorkspaceSnapshot(..))));
    core.kill();
    let got = loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::WorkspaceEvent(..) => continue,
            m => break m,
        }
    };
    assert_eq!(got, Message::WorkspaceDisconnected(Workspace::HerdrApp));
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
}

#[test]
fn session_resyncs_periodically_so_stale_rows_cannot_stick() {
    let path = sock("resync");
    let _core = FakeCore::start(path.clone(), 1);
    let (out, rx) = mpsc::channel();
    let stop = AtomicBool::new(false);
    let v = view();
    let end = std::thread::scope(|s| {
        let h = s.spawn(|| run_app_session_with(&mut UnixTransport { path: path.clone() }, &v, &out, &stop, Duration::from_millis(300)));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Message::WorkspaceSnapshot(..))));
        h.join().unwrap()
    });
    assert_eq!(end, SessionEnd::Lost, "ends after the resync interval so the supervisor fetches a fresh snapshot");
}
