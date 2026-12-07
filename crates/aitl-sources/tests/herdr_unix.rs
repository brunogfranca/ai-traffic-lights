#![cfg(unix)]
use aitl_core::{Message, Workspace};
use aitl_sources::herdr::session::HerdrTransport;
use aitl_sources::herdr::supervisor::{backoff, supervise};
use aitl_sources::herdr::unix::UnixTransport;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod common;
use common::{sock, FakeHerdr};

#[test]
fn backoff_doubles_to_thirty_seconds() {
    let secs: Vec<u64> = (0..7).map(|a| backoff(a).as_secs()).collect();
    assert_eq!(secs, vec![1, 2, 4, 8, 16, 30, 30]);
}

#[test]
fn connects_and_streams_from_fake_server() {
    let path = sock("stream");
    let _srv = FakeHerdr::start(path.clone());
    let mut t = UnixTransport { path };
    let (out, rx) = mpsc::channel();
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| aitl_sources::herdr::session::run_session(&mut t, &out, &stop));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::WorkspaceSnapshot(Workspace::Herdr, _))));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::WorkspaceEvent(Workspace::Herdr, _))));
        stop.store(true, Ordering::SeqCst);
    });
}

#[test]
fn quick_restart_resyncs_without_disconnect() {
    // A Herdr restart that is back by the next attempt must not wipe rows
    // (that would re-blink finished panes): the new snapshot reconciles them.
    let path = sock("restart");
    let srv = FakeHerdr::start(path.clone());
    let (out, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (p2, s2) = (path.clone(), stop.clone());
    let restarted = Arc::new(Mutex::new(None));
    let (r2, p3) = (restarted.clone(), path.clone());
    let h = std::thread::spawn(move || supervise(move || Box::new(UnixTransport { path: p2.clone() }) as Box<dyn HerdrTransport>, out, s2, move |_| {
        let mut r = r2.lock().unwrap();
        if r.is_none() { *r = Some(FakeHerdr::start(p3.clone())); }
    }));
    assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::WorkspaceSnapshot(Workspace::Herdr, _))));
    srv.kill();
    loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::WorkspaceDisconnected(Workspace::Herdr) => panic!("must not disconnect when Herdr is back on the next attempt"),
            Message::WorkspaceSnapshot(Workspace::Herdr, _) => break,
            _ => {}
        }
    }
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
}

#[test]
fn herdr_down_sends_disconnected_after_failed_reconnect() {
    let path = sock("down");
    let srv = FakeHerdr::start(path.clone());
    let (out, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (p2, s2) = (path.clone(), stop.clone());
    let h = std::thread::spawn(move || supervise(move || Box::new(UnixTransport { path: p2.clone() }) as Box<dyn HerdrTransport>, out, s2, |_| std::thread::sleep(Duration::from_millis(20))));
    assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::WorkspaceSnapshot(Workspace::Herdr, _))));
    srv.kill();
    let got = loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::WorkspaceEvent(Workspace::Herdr, _) => continue,
            m => break m,
        }
    };
    assert_eq!(got, Message::WorkspaceDisconnected(Workspace::Herdr));
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
}

#[test]
fn dropping_a_connection_closes_its_socket() {
    use std::io::Read;
    let path = sock("close");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let mut t = UnixTransport { path };
    let conn = t.open().unwrap();
    let (mut server_side, _) = listener.accept().unwrap();
    drop(conn);
    server_side.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = [0u8; 8];
    assert_eq!(server_side.read(&mut buf).unwrap(), 0, "server sees EOF once the client drops the connection");
}

#[test]
fn missing_socket_backs_off_without_spamming() {
    let path = sock("missing");
    let (out, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let sleeps = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    let (s2, sl, c2) = (stop.clone(), sleeps.clone(), calls.clone());
    supervise(move || Box::new(UnixTransport { path: path.clone() }) as Box<dyn HerdrTransport>, out, stop, move |d| {
        sl.lock().unwrap().push(d.as_secs());
        if c2.fetch_add(1, Ordering::SeqCst) == 2 { s2.store(true, Ordering::SeqCst); }
    });
    assert_eq!(*sleeps.lock().unwrap(), vec![1, 2, 4]);
    assert!(rx.try_recv().is_err(), "no Disconnected before any successful session");
}
