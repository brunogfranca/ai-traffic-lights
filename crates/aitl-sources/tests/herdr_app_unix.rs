#![cfg(unix)]
use aitl_core::{HerdrStatus, Message, Workspace};
use aitl_sources::herdr::session::{HerdrTransport, SessionEnd};
use aitl_sources::herdr::supervisor::supervise_with;
use aitl_sources::herdr::unix::UnixTransport;
use aitl_sources::herdr_app::protocol::View;
use aitl_sources::herdr_app::session::run_app_session;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn fx(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr_app/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap().trim().to_string()
}

fn sock(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aitl-hc-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("core.sock");
    let _ = std::fs::remove_file(&p);
    p
}

/// Fake herdr-core: one-off replies for discover/status/machines, a snapshot plus one event for subscribe.
struct FakeCore { path: PathBuf, stop: Arc<AtomicBool>, conns: Arc<Mutex<Vec<UnixStream>>> }

impl FakeCore {
    fn start(path: PathBuf, generation: u8) -> FakeCore {
        let listener = UnixListener::bind(&path).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let conns = Arc::new(Mutex::new(Vec::new()));
        let (s, c) = (stop.clone(), conns.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if s.load(Ordering::SeqCst) { break; }
                let Ok(conn) = conn else { continue };
                c.lock().unwrap().push(conn.try_clone().unwrap());
                std::thread::spawn(move || serve(conn, generation));
            }
        });
        FakeCore { path, stop, conns }
    }
    fn kill(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.path);
        for c in self.conns.lock().unwrap().iter() { let _ = c.shutdown(std::net::Shutdown::Both); }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn serve(conn: UnixStream, generation: u8) {
    let mut w = conn.try_clone().unwrap();
    for line in BufReader::new(conn).lines() {
        let Ok(line) = line else { return };
        let reply = if line.contains("rpc.discover") {
            format!(r#"{{"jsonrpc":"2.0","id":1,"result":{{"openrpc":"1.3.2","info":{{"description":"Terminal runtime. Protocol generation {generation}. Errors."}}}}}}"#)
        } else if line.contains("server.status") { fx("server_status_wsl.json") }
        else if line.contains("machine.list") { fx("machine_list.json") }
        else if line.contains("events.subscribe") {
            let _ = writeln!(w, "{}", fx("snapshot.json"));
            fx("event_status_working.json").replace("\"working\"", "\"done\"")
        } else { continue };
        if writeln!(w, "{reply}").is_err() { return; }
    }
}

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
