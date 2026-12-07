//! Host side of the WSL relay: one stdio channel carrying Herdr connections and hook lines.
//! The relay protocol is documented at the top of `relay.py`.

use crate::herdr::session::{Conn, HerdrTransport};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The relay script, embedded in the binary.
pub const RELAY_PY: &str = include_str!("relay.py");

/// `wsl.exe` arguments that run the relay in `distro`. The script travels
/// base64-encoded on the command line, so the relay's stdin stays free and no
/// quoting is involved. The distro name is always one separate argument.
pub fn launcher_args(distro: &str) -> Vec<String> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(RELAY_PY);
    let code = format!("import base64;exec(base64.b64decode('{b64}'))");
    ["-d", distro, "-e", "python3", "-u", "-c", &code].map(String::from).to_vec()
}

type Routes = Arc<Mutex<HashMap<u64, Sender<String>>>>;
type Pending = Arc<Mutex<HashMap<u64, Sender<bool>>>>;

/// Herdr connections and hook lines multiplexed over one relay process.
pub struct MuxTransport {
    stdin: Arc<Mutex<ChildStdin>>,
    routes: Routes,
    pending: Pending,
    next: u64,
    hooks: Option<Receiver<String>>,
    ready: Receiver<()>,
    is_ready: bool,
}

impl MuxTransport {
    /// True once the relay said hello (it holds its lock and listens for hooks).
    pub fn wait_ready(&mut self, timeout: Duration) -> bool {
        if !self.is_ready {
            self.is_ready = self.ready.recv_timeout(timeout).is_ok();
        }
        self.is_ready
    }

    /// The hook lines arriving through this relay (can be taken once).
    pub fn take_hooks(&mut self) -> Option<Receiver<String>> {
        self.hooks.take()
    }
}

fn write_op(stdin: &Mutex<ChildStdin>, op: &Value) -> std::io::Result<()> {
    let mut s = stdin.lock().map_err(|_| std::io::Error::other("poisoned"))?;
    writeln!(s, "{op}")?;
    s.flush()
}

impl HerdrTransport for MuxTransport {
    fn open(&mut self) -> std::io::Result<Conn> {
        self.open_target(None)
    }
}

/// Asks this distro's herdr-core (through the relay) for its permanent id.
pub fn relay_core_id(mux: &mut MuxTransport) -> Option<String> {
    let conn = mux.open_target(Some("hc")).ok()?;
    conn.tx.send(crate::herdr_app::protocol::request(2, "server.status", json!({}))).ok()?;
    loop {
        let line = conn.rx.recv_timeout(Duration::from_secs(5)).ok()?;
        if let Some(crate::herdr_app::protocol::Incoming::Status { core_id, .. }) = crate::herdr_app::protocol::parse(&line) {
            return Some(core_id);
        }
    }
}

impl MuxTransport {
    /// Opens a connection through the relay: Herdr's socket, or `"hc"` for herdr-core.
    pub fn open_target(&mut self, target: Option<&str>) -> std::io::Result<Conn> {
        let c = self.next;
        self.next += 1;
        let (line_tx, rx) = mpsc::channel();
        let (ok_tx, ok_rx) = mpsc::channel();
        self.routes.lock().unwrap().insert(c, line_tx);
        self.pending.lock().unwrap().insert(c, ok_tx);
        let mut op = json!({ "op": "open", "c": c });
        if let Some(t) = target {
            op["target"] = json!(t);
        }
        write_op(&self.stdin, &op)?;
        if ok_rx.recv_timeout(Duration::from_secs(3)) != Ok(true) {
            self.routes.lock().unwrap().remove(&c);
            return Err(std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "relay could not reach Herdr"));
        }
        // Lines sent on `tx` go to Herdr; dropping `tx` closes the connection.
        let (tx, to_send) = mpsc::channel::<String>();
        let stdin = self.stdin.clone();
        std::thread::spawn(move || {
            for data in to_send {
                if write_op(&stdin, &json!({ "op": "line", "c": c, "data": data })).is_err() {
                    return;
                }
            }
            let _ = write_op(&stdin, &json!({ "op": "close", "c": c }));
        });
        Ok(Conn { tx, rx })
    }
}

/// Starts the relay (`wsl.exe` + `launcher_args`, or `python3 relay.py` in tests).
pub fn spawn_relay(mut cmd: Command) -> std::io::Result<(MuxTransport, Child)> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let stdin = Arc::new(Mutex::new(child.stdin.take().expect("piped stdin")));
    let stdout = child.stdout.take().expect("piped stdout");
    let routes: Routes = Arc::default();
    let pending: Pending = Arc::default();
    let (hooks_tx, hooks) = mpsc::channel();
    let (ready_tx, ready) = mpsc::channel();
    let (r, p) = (routes.clone(), pending.clone());
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            let c = v.get("c").and_then(Value::as_u64);
            let data = v.get("data").and_then(Value::as_str).unwrap_or("").to_string();
            match (v.get("op").and_then(Value::as_str), c) {
                (Some("hello"), _) => {
                    let _ = ready_tx.send(());
                }
                (Some("opened"), Some(c)) => {
                    if let Some(ok) = p.lock().unwrap().remove(&c) {
                        let _ = ok.send(true);
                    }
                }
                (Some("open_failed"), Some(c)) => {
                    if let Some(ok) = p.lock().unwrap().remove(&c) {
                        let _ = ok.send(false);
                    }
                }
                (Some("line"), Some(c)) => {
                    if let Some(tx) = r.lock().unwrap().get(&c) {
                        let _ = tx.send(data);
                    }
                }
                (Some("closed"), Some(c)) => {
                    r.lock().unwrap().remove(&c); // drops the sender: that Conn's rx ends
                }
                (Some("hook"), _) => {
                    let _ = hooks_tx.send(data);
                }
                _ => {} // "log" and anything unknown
            }
        }
        // Relay gone: end every connection.
        r.lock().unwrap().clear();
        p.lock().unwrap().clear();
    });
    let mux = MuxTransport { stdin, routes, pending, next: 1, hooks: Some(hooks), ready, is_ready: false };
    Ok((mux, child))
}
