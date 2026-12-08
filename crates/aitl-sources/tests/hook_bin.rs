use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn binary_exits_zero_silently_without_app() {
    let missing = if cfg!(windows) { "aitl-hook-test-missing".to_string() } else { std::env::temp_dir().join("aitl-missing.sock").display().to_string() };
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aitl-hook"))
        .args(["done", "--aitl-v1", "--endpoint", &missing])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"session_id":"s","cwd":"/x"}"#).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    assert!(start.elapsed() < Duration::from_secs(1));
}
