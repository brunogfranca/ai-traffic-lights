//! Windows smoke test: `cargo run -p aitl-sources --example relay_smoke -- Ubuntu`
//! Starts the real relay through wsl.exe, asks Herdr for its agent list, then
//! prints hook lines for 20 s.
use aitl_sources::herdr::{protocol, session::HerdrTransport};
use aitl_sources::wsl::mux::{launcher_args, spawn_relay};
use base64::Engine;
use std::process::Command;
use std::time::{Duration, Instant};

fn main() {
    let distro = std::env::args().nth(1).unwrap_or_else(|| "Ubuntu".into());
    let mut cmd = Command::new("wsl.exe");
    cmd.args(launcher_args(&distro));
    let (mut mux, mut child) = spawn_relay(cmd).expect("spawn relay");
    println!("ready: {}", mux.wait_ready(Duration::from_secs(10)));
    let hooks = mux.take_hooks().unwrap();
    match mux.open() {
        Ok(c) => {
            c.tx.send(protocol::agent_list("smoke")).unwrap();
            let reply = c.rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default();
            println!("herdr reply: {}", &reply[..reply.len().min(120)]);
        }
        Err(e) => println!("herdr open failed: {e}"),
    }
    // Send one hook line from inside WSL, as a real hook would (same environment as the relay).
    let sender = "import socket,os\ns=socket.socket(socket.AF_UNIX)\ns.connect(os.path.expanduser('~/.cache/aitl/hook.sock'))\ns.sendall(b'{\"v\":1,\"state\":\"done\",\"session_id\":\"smoke\",\"cwd\":\"/tmp/smoke\",\"herdr_pane\":null}\\n')\nprint('sent')";
    let b64 = base64::engine::general_purpose::STANDARD.encode(sender);
    let out = Command::new("wsl.exe")
        .args(["-d", &distro, "-e", "python3", "-c", &format!("import base64;exec(base64.b64decode('{b64}'))")])
        .output();
    println!("sender: {:?}", out.map(|o| (o.status.code(), String::from_utf8_lossy(&o.stdout).trim().to_string(), String::from_utf8_lossy(&o.stderr).trim().to_string())));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Ok(h) = hooks.recv_timeout(Duration::from_millis(500)) {
            println!("hook: {h}");
        }
    }
    let _ = child.kill();
    println!("done");
}
