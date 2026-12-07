//! Throwaway spike host (Windows): runs relay.py inside a WSL distro through
//! wsl.exe, prints what it forwards, and measures hook latency.
//! Usage: wsl-relay-spike <distro>     (type `snapshot`, `resubscribe` or `quit`)

use base64::Engine;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, thread};

const RELAY: &str = include_str!("../relay.py");

fn now_ns() -> i128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as i128
}

fn main() {
    let distro = env::args().nth(1).unwrap_or_else(|| "Ubuntu".into());
    // Script travels base64-encoded on the command line (no quoting issues),
    // so the relay's stdin stays free for commands.
    let b64 = base64::engine::general_purpose::STANDARD.encode(RELAY);
    let launcher = format!("import base64;exec(base64.b64decode('{b64}'))");
    let mut backoff = 1;
    loop {
        let started = SystemTime::now();
        let mut child = Command::new("wsl.exe")
            .args(["-d", &distro, "-e", "python3", "-u", "-c", &launcher])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn wsl.exe");
        let stdin = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let fwd = stdin.clone();
        thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if writeln!(fwd.lock().unwrap(), "{line}").is_err() { break; }
            }
        });
        let mut lat: Vec<f64> = Vec::new();
        for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("hook ") {
                let ts = serde_json::from_str::<serde_json::Value>(rest).ok()
                    .and_then(|v| v["ts_ns"].as_i64()).unwrap_or(0) as i128;
                let _ = writeln!(stdin.lock().unwrap(), "ack {ts}"); // echo for the one-clock RTT
                let ms = (now_ns() - ts) as f64 / 1e6;
                lat.push(ms);
                let mut s = lat.clone();
                s.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let p = |q: f64| s[((s.len() - 1) as f64 * q) as usize];
                println!("hook +{ms:.1} ms  (n={} p50={:.1} p95={:.1})  {rest}", s.len(), p(0.5), p(0.95));
            } else {
                println!("{line}");
            }
        }
        let status = child.wait();
        println!("relay exited after {:?}: {status:?}; restarting in {backoff}s", started.elapsed().unwrap_or_default());
        thread::sleep(Duration::from_secs(backoff));
        backoff = (backoff * 2).min(30);
    }
}
