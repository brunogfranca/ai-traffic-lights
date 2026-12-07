use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn hook_mode_exits_zero_silently_without_app() {
    let missing = if cfg!(windows) { "aitl-test-missing-pipe".to_string() } else { std::env::temp_dir().join("aitl-missing.sock").display().to_string() };
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aitl"))
        .args(["hook", "done", "--aitl-v1"])
        .env("AITL_HOOK_ENDPOINT", &missing)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"session_id":"s","cwd":"/x"}"#).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    assert!(start.elapsed() < Duration::from_secs(1));
}
