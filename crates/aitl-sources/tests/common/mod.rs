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
                if s.load(Ordering::SeqCst) { break; }
                let Ok(conn) = conn else { continue };
                c.lock().unwrap().push(conn.try_clone().unwrap());
                std::thread::spawn(move || serve(conn));
            }
        });
        FakeHerdr { path, stop, conns }
    }
    pub fn kill(self) {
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

