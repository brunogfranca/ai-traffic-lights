//! Running wsl.exe (or anything) with a deadline: a wedged WSL service must not hang the app.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// How long any single wsl.exe call may take.
pub const WSL_LIMIT: Duration = Duration::from_secs(10);

/// Runs `cmd` and returns its output, or `None` if it fails to start or
/// is still running after `limit` (then it is killed).
pub fn output_within(cmd: &mut Command, limit: Duration) -> Option<Output> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_quick_command_returns_its_output() {
        let mut c = if cfg!(windows) { let mut c = Command::new("cmd"); c.args(["/c", "echo hi"]); c } else { let mut c = Command::new("echo"); c.arg("hi"); c };
        let out = output_within(&mut c, Duration::from_secs(5)).expect("output");
        assert!(String::from_utf8_lossy(&out.stdout).contains("hi"));
    }

    #[test]
    fn a_hung_command_is_killed_at_the_deadline() {
        let mut c = if cfg!(windows) { let mut c = Command::new("ping"); c.args(["-n", "10", "127.0.0.1"]); c } else { let mut c = Command::new("sleep"); c.arg("10"); c };
        let t = Instant::now();
        assert!(output_within(&mut c, Duration::from_millis(300)).is_none());
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
