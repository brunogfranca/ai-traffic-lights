#![cfg(unix)]
mod common;
use aitl_sources::herdr::protocol;
use aitl_sources::herdr::session::HerdrTransport;
use aitl_sources::hook::{send, Endpoint};
use aitl_sources::wsl::mux::{launcher_args, spawn_relay, RELAY_PY};
use common::{sock, FakeHerdr};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn home(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!("aitl-relay-home-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    std::fs::create_dir_all(&h).unwrap();
    h
}

fn relay_cmd(home: &Path, herdr: &Path) -> Command {
    // One script file per relay: tests run in parallel, and rewriting a shared file
    // while another python3 is reading it made relays exit without saying hello.
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let script = std::env::temp_dir().join(format!("aitl-relay-{}-{n}.py", std::process::id()));
    std::fs::write(&script, RELAY_PY).unwrap();
    let mut c = Command::new("python3");
    c.arg("-u").arg(script).env("HOME", home).env("HERDR_SOCKET_PATH", herdr);
    c
}

fn wait_exit(child: &mut std::process::Child, within: Duration) -> Option<i32> {
    let start = Instant::now();
    while start.elapsed() < within {
        if let Ok(Some(st)) = child.try_wait() { return st.code(); }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn relay_says_hello_and_forwards_hook_lines() {
    let h = home("hello");
    let (mut mux, mut child) = spawn_relay(relay_cmd(&h, &sock("hello-herdr"))).unwrap();
    assert!(mux.wait_ready(Duration::from_secs(3)), "hello");
    let hooks = mux.take_hooks().unwrap();
    assert!(send(&Endpoint::UnixPath(h.join(".cache/aitl/hook.sock")), "{\"v\":1}", Duration::from_millis(500)));
    assert_eq!(hooks.recv_timeout(Duration::from_secs(2)).unwrap(), "{\"v\":1}");
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn hook_socket_is_listening_when_relay_says_hello() {
    // "hello" means ready: a hook sent right after it must not be lost.
    for i in 0..10 {
        let h = home(&format!("ready{i}"));
        let (mut mux, mut child) = spawn_relay(relay_cmd(&h, &sock(&format!("ready{i}-herdr")))).unwrap();
        assert!(mux.wait_ready(Duration::from_secs(3)), "hello");
        assert!(h.join(".cache/aitl/hook.sock").exists(), "hook socket bound before hello (run {i})");
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[test]
fn relay_proxies_two_herdr_connections_independently() {
    let h = home("two");
    let herdr = sock("two-herdr");
    let _srv = FakeHerdr::start(herdr.clone());
    let (mut mux, mut child) = spawn_relay(relay_cmd(&h, &herdr)).unwrap();
    assert!(mux.wait_ready(Duration::from_secs(3)));
    let a = mux.open().unwrap();
    let b = mux.open().unwrap();
    a.tx.send(protocol::agent_list("x")).unwrap();
    b.tx.send(protocol::subscribe_pane("y", "w5:p1")).unwrap();
    assert!(a.rx.recv_timeout(Duration::from_secs(2)).unwrap().contains("agent_list"));
    assert!(b.rx.recv_timeout(Duration::from_secs(2)).unwrap().contains("subscription_started"));
    assert!(b.rx.recv_timeout(Duration::from_secs(2)).unwrap().contains("agent_status_changed"));
    assert!(a.rx.recv_timeout(Duration::from_millis(200)).is_err(), "a only sees its own replies");
    let _ = child.kill();
}

#[test]
fn relay_exits_when_stdin_closes() {
    let h = home("eof");
    let mut child = relay_cmd(&h, &sock("eof-herdr")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    drop(child.stdin.take());
    assert!(wait_exit(&mut child, Duration::from_secs(3)).is_some(), "relay must not outlive the host");
}

#[test]
fn second_relay_refuses_while_first_holds_lock() {
    let h = home("lock");
    let herdr = sock("lock-herdr");
    let (mut mux, mut first) = spawn_relay(relay_cmd(&h, &herdr)).unwrap();
    assert!(mux.wait_ready(Duration::from_secs(3)));
    let mut second = relay_cmd(&h, &herdr).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    assert_eq!(wait_exit(&mut second, Duration::from_secs(3)), Some(3));
    let hooks = mux.take_hooks().unwrap();
    assert!(send(&Endpoint::UnixPath(h.join(".cache/aitl/hook.sock")), "still-first", Duration::from_millis(500)));
    assert_eq!(hooks.recv_timeout(Duration::from_secs(2)).unwrap(), "still-first");
    let _ = first.kill();
}

#[test]
fn garbage_from_host_is_ignored() {
    let h = home("garbage");
    let herdr = sock("garbage-herdr");
    let _srv = FakeHerdr::start(herdr.clone());
    let mut child = relay_cmd(&h, &herdr).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "not json").unwrap();
    writeln!(stdin, "{{\"op\":\"teleport\"}}").unwrap();
    writeln!(stdin, "{{\"op\":\"open\",\"c\":1}}").unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let start = Instant::now();
    let mut opened = false;
    let mut line = String::new();
    while start.elapsed() < Duration::from_secs(3) && !opened {
        line.clear();
        if out.read_line(&mut line).unwrap() == 0 { break; }
        opened = line.contains("\"opened\"");
    }
    assert!(opened, "relay survived garbage and still opened a connection");
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn launcher_args_keep_distro_as_one_argument() {
    let a = launcher_args("My Distro ü");
    assert_eq!(&a[..2], &["-d".to_string(), "My Distro ü".to_string()]);
    assert_eq!(&a[2..6], &["-e", "python3", "-u", "-c"].map(String::from));
    assert!(a[6].starts_with("import base64;exec(base64.b64decode('"));
}

#[test]
fn relay_opens_herdr_core_target() {
    use std::os::unix::net::UnixListener;
    let h = home("hc");
    let runtime = h.join("run");
    std::fs::create_dir_all(runtime.join("herdr-core")).unwrap();
    let listener = UnixListener::bind(runtime.join("herdr-core/default.sock")).unwrap();
    std::thread::spawn(move || {
        if let Ok((conn, _)) = listener.accept() {
            let mut w = conn.try_clone().unwrap();
            for line in BufReader::new(conn).lines() {
                if line.unwrap().contains("server.status") {
                    writeln!(w, r#"{{"jsonrpc":"2.0","id":2,"result":{{"core":{{"id":"c0re-wsl","name":"box"}}}}}}"#).unwrap();
                }
            }
        }
    });
    let mut cmd = relay_cmd(&h, &sock("hc-herdr"));
    cmd.env("XDG_RUNTIME_DIR", &runtime);
    let (mut mux, mut child) = spawn_relay(cmd).unwrap();
    assert!(mux.wait_ready(Duration::from_secs(3)));
    assert_eq!(aitl_sources::wsl::mux::relay_core_id(&mut mux).as_deref(), Some("c0re-wsl"));
    let _ = child.kill();
    let _ = child.wait();
}
