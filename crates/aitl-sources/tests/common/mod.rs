//! Shared test helpers: fixtures, temp socket paths, a fake Herdr server.
#![allow(dead_code)]
#![cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap().trim().to_string()
}

pub fn sock(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aitl-herdr-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("herdr.sock");
    let _ = std::fs::remove_file(&p);
    p
}

/// Minimal fake Herdr: answers agent.list and subscriptions from fixtures.
pub struct FakeHerdr { pub path: PathBuf, stop: Arc<AtomicBool>, conns: Arc<Mutex<Vec<UnixStream>>> }

impl FakeHerdr {
    pub fn start(path: PathBuf) -> FakeHerdr {
        let listener = UnixListener::bind(&path).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let conns = Arc::new(Mutex::new(Vec::new()));
        let (s, c) = (stop.clone(), conns.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(conn) = conn else { continue };
                // Checked under the lock kill() holds, so a connection accepted while
                // the server is being killed is shut too (it used to keep a session alive).
                let mut list = c.lock().unwrap();
                if s.load(Ordering::SeqCst) { let _ = conn.shutdown(std::net::Shutdown::Both); break; }
                list.push(conn.try_clone().unwrap());
                drop(list);
                std::thread::spawn(move || serve(conn));
            }
        });
        FakeHerdr { path, stop, conns }
    }
    pub fn kill(self) {
        // Socket file first: a reconnect must fail, not queue on a server that is
        // going away (it would hang the session instead of reporting it gone).
        let _ = std::fs::remove_file(&self.path);
        let conns = self.conns.lock().unwrap();
        self.stop.store(true, Ordering::SeqCst);
        for c in conns.iter() { let _ = c.shutdown(std::net::Shutdown::Both); }
        // Connections already queued are accepted later and shut by the accept loop.
    }
}

fn serve(conn: UnixStream) {
    let mut w = conn.try_clone().unwrap();
    for line in BufReader::new(conn).lines() {
        let Ok(line) = line else { return };
        // Like real Herdr: a one-off request is answered, then the connection closes.
        if line.contains("agent.list") {
            let _ = writeln!(w, "{}", fixture("agent_list.json"));
            return;
        }
        let reply = if false { vec![] }
            else if line.contains("pane.agent_status_changed") { vec![fixture("subscription_started.json"), fixture("status_working.json")] }
            else { vec![fixture("subscription_started.json")] };
        for r in reply { if writeln!(w, "{r}").is_err() { return; } }
    }
}


/// Fake herdr-core (Herdr app): discover/status/machines replies, a snapshot plus one event on subscribe.
pub fn fx(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr_app/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap().trim().to_string()
}

pub fn hc_sock(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aitl-hc-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("core.sock");
    let _ = std::fs::remove_file(&p);
    p
}

/// Fake herdr-core: one-off replies for discover/status/machines, a snapshot plus one event for subscribe.
pub struct FakeCore { pub path: PathBuf, stop: Arc<AtomicBool>, conns: Arc<Mutex<Vec<UnixStream>>> }

impl FakeCore {
    pub fn start(path: PathBuf, generation: u8) -> FakeCore {
        let listener = UnixListener::bind(&path).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let conns = Arc::new(Mutex::new(Vec::new()));
        let (s, c) = (stop.clone(), conns.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(conn) = conn else { continue };
                // Checked under the lock kill() holds, so a connection accepted while
                // the server is being killed is shut too (it used to keep a session alive).
                let mut list = c.lock().unwrap();
                if s.load(Ordering::SeqCst) { let _ = conn.shutdown(std::net::Shutdown::Both); break; }
                list.push(conn.try_clone().unwrap());
                drop(list);
                std::thread::spawn(move || serve_core(conn, generation));
            }
        });
        FakeCore { path, stop, conns }
    }
    pub fn kill(self) {
        // Socket file first: a reconnect must fail, not queue on a server that is
        // going away (it would hang the session instead of reporting it gone).
        let _ = std::fs::remove_file(&self.path);
        let conns = self.conns.lock().unwrap();
        self.stop.store(true, Ordering::SeqCst);
        for c in conns.iter() { let _ = c.shutdown(std::net::Shutdown::Both); }
        // Connections already queued are accepted later and shut by the accept loop.
    }
}

fn serve_core(conn: UnixStream, generation: u8) {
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

