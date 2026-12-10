//! The hook helper: read Claude's hook stdin, send one line to the app.

use crate::wire::{HookLine, HookState, VERSION};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

/// Where the app listens for hook lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// Unix domain socket (macOS, Linux, and the relay inside WSL).
    UnixPath(PathBuf),
    /// Windows named pipe name, without the `\\.\pipe\` prefix.
    WindowsPipe(String),
}

/// The app's listening endpoint on this OS.
pub fn default_endpoint() -> Endpoint {
    if cfg!(windows) {
        return Endpoint::WindowsPipe("aitl-hook".into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        Endpoint::UnixPath(home.join("Library/Application Support/io.github.brunogfranca.aitl/hook.sock"))
    } else {
        // Linux is a dev host only; avoid the WSL relay's ~/.cache/aitl/hook.sock.
        Endpoint::UnixPath(home.join(".cache/aitl/native-hook.sock"))
    }
}

/// Builds the line from Claude's hook stdin JSON (`session_id`, `cwd`, `tool_name`); garbage gives empty fields.
pub fn build_line(state: HookState, stdin_json: &str, herdr_pane: Option<String>, hc_terminal: Option<String>) -> HookLine {
    let v: serde_json::Value = serde_json::from_str(stdin_json).unwrap_or_default();
    let field = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let tool = Some(field("tool_name")).filter(|t| !t.is_empty());
    // Claude ended its reply but a background task it started is still running:
    // it may pick up again by itself when the task finishes (the core decides).
    let running = v.get("background_tasks").and_then(|t| t.as_array()).is_some_and(|tasks| {
        tasks.iter().any(|t| t.get("status").and_then(|s| s.as_str()) == Some("running"))
    });
    let state = if state == HookState::Done && running { HookState::Background } else { state };
    HookLine { v: VERSION, state, session_id: field("session_id"), cwd: field("cwd"), herdr_pane, hc_terminal, tool }
}

/// Sends `line` plus a newline. Gives up after `timeout`; false on any failure.
pub fn send(endpoint: &Endpoint, line: &str, timeout: Duration) -> bool {
    let (tx, rx) = mpsc::channel();
    let endpoint = endpoint.clone();
    let payload = format!("{line}\n");
    // Connecting can block (e.g. a full backlog), so it runs on a thread we can abandon.
    std::thread::spawn(move || {
        let _ = tx.send(connect_and_write(&endpoint, payload.as_bytes()).is_ok());
    });
    rx.recv_timeout(timeout).unwrap_or(false)
}

fn connect_and_write(endpoint: &Endpoint, bytes: &[u8]) -> std::io::Result<()> {
    use interprocess::local_socket::{prelude::*, GenericFilePath, GenericNamespaced, Stream};
    let name = match endpoint {
        Endpoint::UnixPath(p) => p.as_path().to_fs_name::<GenericFilePath>()?,
        Endpoint::WindowsPipe(n) => n.as_str().to_ns_name::<GenericNamespaced>()?,
    };
    let mut stream = Stream::connect(name)?;
    stream.write_all(bytes)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::HookState;
    use std::time::Instant;

    #[test]
    fn build_line_reads_session_and_cwd() {
        let l = build_line(HookState::Done, r#"{"session_id":"s1","cwd":"/x/proj","hook_event_name":"Stop"}"#, Some("w5:p1".into()), None);
        assert_eq!((l.session_id.as_str(), l.cwd.as_str(), l.herdr_pane.as_deref()), ("s1", "/x/proj", Some("w5:p1")));
        assert_eq!(l.state, HookState::Done);
        assert_eq!(l.tool, None);
        let l = build_line(HookState::Ask, r#"{"session_id":"s1","cwd":"/x","tool_name":"Bash"}"#, None, None);
        assert_eq!(l.tool.as_deref(), Some("Bash"));
    }

    #[test]
    fn stopping_with_background_tasks_running_is_background() {
        // Claude ends its reply but picks up again by itself when the task finishes.
        let running = r#"{"session_id":"s1","hook_event_name":"Stop","background_tasks":[{"id":"b1","type":"shell","status":"running","command":"sleep 10"}]}"#;
        assert_eq!(build_line(HookState::Done, running, None, None).state, HookState::Background);
        let finished = r#"{"session_id":"s1","background_tasks":[{"id":"b1","type":"shell","status":"completed"}]}"#;
        assert_eq!(build_line(HookState::Done, finished, None, None).state, HookState::Done);
        let none = r#"{"session_id":"s1","background_tasks":[]}"#;
        assert_eq!(build_line(HookState::Done, none, None, None).state, HookState::Done);
        assert_eq!(build_line(HookState::Done, r#"{"session_id":"s1"}"#, None, None).state, HookState::Done);
        // Only Done changes: a question or an end is still that.
        assert_eq!(build_line(HookState::Ask, running, None, None).state, HookState::Ask);
        assert_eq!(build_line(HookState::End, running, None, None).state, HookState::End);
    }

    #[test]
    fn build_line_tolerates_garbage_stdin() {
        let l = build_line(HookState::Working, "not json", None, None);
        assert_eq!((l.session_id.as_str(), l.cwd.as_str()), ("", ""));
    }

    #[cfg(unix)]
    #[test]
    fn send_delivers_one_line_to_unix_socket() {
        use std::io::BufRead;
        let dir = std::env::temp_dir().join(format!("aitl-hook-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hook.sock");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let ok = send(&Endpoint::UnixPath(path.clone()), "hello", Duration::from_millis(300));
        assert!(ok);
        let (conn, _) = listener.accept().unwrap();
        let mut got = String::new();
        std::io::BufReader::new(conn).read_line(&mut got).unwrap();
        assert_eq!(got, "hello\n");
    }

    #[test]
    fn send_returns_false_fast_when_nobody_listens() {
        let ep = if cfg!(windows) {
            Endpoint::WindowsPipe("aitl-hook-test-nobody".into())
        } else {
            Endpoint::UnixPath(std::env::temp_dir().join("aitl-no-such.sock"))
        };
        let start = Instant::now();
        assert!(!send(&ep, "x", Duration::from_millis(300)));
        assert!(start.elapsed() < Duration::from_millis(400), "{:?}", start.elapsed());
    }
}
