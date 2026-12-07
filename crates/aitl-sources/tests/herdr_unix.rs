#![cfg(unix)]
use aitl_core::Message;
use aitl_sources::herdr::session::HerdrTransport;
use aitl_sources::herdr::supervisor::{backoff, supervise};
use aitl_sources::herdr::unix::UnixTransport;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap().trim().to_string()
}

fn sock(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aitl-herdr-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("herdr.sock");
    let _ = std::fs::remove_file(&p);
    p
}

/// Minimal fake Herdr: answers agent.list and subscriptions from fixtures.
struct FakeHerdr { path: PathBuf, stop: Arc<AtomicBool>, conns: Arc<Mutex<Vec<UnixStream>>> }

impl FakeHerdr {
    fn start(path: PathBuf) -> FakeHerdr {
        let listener = UnixListener::bind(&path).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let conns = Arc::new(Mutex::new(Vec::new()));
        let (s, c) = (stop.clone(), conns.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if s.load(Ordering::SeqCst) { break; }
                let Ok(conn) = conn else { continue };
                c.lock().unwrap().push(conn.try_clone().unwrap());
                std::thread::spawn(move || serve(conn));
            }
        });
        FakeHerdr { path, stop, conns }
    }
    fn kill(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.path); // wake accept
        for c in self.conns.lock().unwrap().iter() { let _ = c.shutdown(std::net::Shutdown::Both); }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn serve(conn: UnixStream) {
    let mut w = conn.try_clone().unwrap();
    for line in BufReader::new(conn).lines() {
        let Ok(line) = line else { return };
        let reply = if line.contains("agent.list") { vec![fixture("agent_list.json")] }
            else if line.contains("pane.agent_status_changed") { vec![fixture("subscription_started.json"), fixture("status_working.json")] }
            else { vec![fixture("subscription_started.json")] };
        for r in reply { if writeln!(w, "{r}").is_err() { return; } }
    }
}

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
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::HerdrSnapshot(_))));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::HerdrEvent(_))));
        stop.store(true, Ordering::SeqCst);
    });
}

#[test]
fn server_restart_sends_disconnected_then_new_snapshot() {
    let path = sock("restart");
    let srv = FakeHerdr::start(path.clone());
    let (out, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (p2, s2) = (path.clone(), stop.clone());
    let h = std::thread::spawn(move || supervise(move || Box::new(UnixTransport { path: p2.clone() }) as Box<dyn HerdrTransport>, out, s2, |_| std::thread::sleep(Duration::from_millis(50))));
    assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Message::HerdrSnapshot(_))));
    srv.kill();
    let mut saw_disconnect = false;
    let mut _srv2_holder: Option<FakeHerdr> = None;
    loop {
        match rx.recv_timeout(Duration::from_secs(3)).expect("message") {
            Message::HerdrDisconnected => { saw_disconnect = true; if _srv2_holder.is_none() { _srv2_holder = Some(FakeHerdr::start(path.clone())); } }
            Message::HerdrSnapshot(_) if saw_disconnect => break,
            _ => {}
        }
    }
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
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
