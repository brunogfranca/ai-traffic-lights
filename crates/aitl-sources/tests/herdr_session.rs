use aitl_core::{HerdrStatus, Message, Workspace};
use aitl_sources::herdr::session::{run_session, Conn, HerdrTransport, SessionEnd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/herdr/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap().trim().to_string()
}

/// Opened connection N replies with `scripts[N]`; `None` at the end of a script closes it.
struct Fake {
    scripts: Vec<Vec<Option<String>>>,
    opened: usize,
    sent: Arc<Mutex<Vec<(usize, String)>>>,
    keep: Vec<Sender<String>>,
    /// Connections from this one on fail to open (Herdr went away).
    fail_from: Option<usize>,
}

impl HerdrTransport for Fake {
    fn open(&mut self) -> std::io::Result<Conn> {
        let n = self.opened;
        self.opened += 1;
        if self.fail_from.is_some_and(|f| n >= f) {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "herdr gone"));
        }
        let (to_fake, from_session) = mpsc::channel::<String>();
        let sent = self.sent.clone();
        std::thread::spawn(move || for l in from_session { sent.lock().unwrap().push((n, l)); });
        let (to_session, rx) = mpsc::channel();
        let mut close = false;
        for item in self.scripts.get(n).cloned().unwrap_or_default() {
            match item { Some(l) => to_session.send(l).unwrap(), None => close = true }
        }
        if !close { self.keep.push(to_session); }
        Ok(Conn { tx: to_fake, rx })
    }
}

fn run(scripts: Vec<Vec<Option<String>>>, want: usize) -> (Vec<Message>, Vec<(usize, String)>, SessionEnd) {
    run_failing(scripts, want, None)
}

fn run_failing(scripts: Vec<Vec<Option<String>>>, want: usize, fail_from: Option<usize>) -> (Vec<Message>, Vec<(usize, String)>, SessionEnd) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let mut fake = Fake { scripts, opened: 0, sent: sent.clone(), keep: vec![], fail_from };
    let (out, rx): (Sender<Message>, Receiver<Message>) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let h = std::thread::spawn(move || run_session(&mut fake, &out, &s2));
    let mut got = Vec::new();
    while got.len() < want {
        match rx.recv_timeout(Duration::from_secs(2)) { Ok(m) => got.push(m), Err(_) => break }
    }
    std::thread::sleep(Duration::from_millis(100));
    stop.store(true, Ordering::SeqCst);
    let end = h.join().unwrap();
    let sent = sent.lock().unwrap().clone();
    (got, sent, end)
}

fn s(x: &str) -> Option<String> { Some(fixture(x)) }

#[test]
fn session_sends_snapshot_then_status_events() {
    let (got, _, _) = run(vec![
        vec![s("agent_list.json"), None],            // one-off request: Herdr closes it
        vec![s("subscription_started.json")],        // global subscription stays open
        vec![s("subscription_started.json"), s("status_working.json"), s("status_done.json")],
    ], 3);
    let Message::WorkspaceSnapshot(Workspace::Herdr, p) = &got[0] else { panic!("{got:?}") };
    assert_eq!(p[0].pane_id, "w5:p1");
    let statuses: Vec<HerdrStatus> = got[1..].iter().map(|m| match m { Message::WorkspaceEvent(Workspace::Herdr, p) => p.status, _ => panic!() }).collect();
    assert_eq!(statuses, vec![HerdrStatus::Working, HerdrStatus::Done]);
    let Message::WorkspaceEvent(Workspace::Herdr, p) = &got[2] else { panic!() };
    assert_eq!(p.name, "demo-project", "status events keep the snapshot's name");
}

#[test]
fn session_subscribes_per_pane_including_late_panes() {
    let (_, sent, _) = run(vec![
        vec![s("agent_list.json"), None],
        vec![s("subscription_started.json"), s("agent_detected.json")],
    ], 2);
    let subs: Vec<&String> = sent.iter().filter(|(_, l)| l.contains("pane.agent_status_changed")).map(|(_, l)| l).collect();
    assert!(subs.iter().any(|l| l.contains("w5:p1")), "{sent:?}");
    assert!(subs.iter().any(|l| l.contains("w5:p2")), "late pane subscribed: {sent:?}");
}

#[test]
fn pane_closed_ends_that_pane() {
    let (got, _, _) = run(vec![
        vec![s("agent_list.json"), None],
        vec![s("subscription_started.json"), s("pane_closed.json")],
    ], 2);
    let Message::WorkspaceEvent(Workspace::Herdr, p) = &got[1] else { panic!("{got:?}") };
    assert_eq!((p.pane_id.as_str(), p.agent.clone()), ("w5:p1", None));
}

#[test]
fn session_returns_lost_when_main_conn_closes() {
    let (_, _, end) = run(vec![vec![s("agent_list.json"), None], vec![s("subscription_started.json"), None]], 1);
    assert_eq!(end, SessionEnd::Lost);
}

#[test]
fn list_connection_closing_after_reply_is_not_a_loss() {
    let (got, _, end) = run(vec![
        vec![s("agent_list.json"), None],
        vec![s("subscription_started.json")],
        vec![s("subscription_started.json"), s("status_working.json")],
    ], 2);
    assert!(matches!(got[1], Message::WorkspaceEvent(Workspace::Herdr, _)), "{got:?}");
    assert_eq!(end, SessionEnd::Stopped, "stopped by the test, not lost");
}

#[test]
fn herdr_gone_right_after_the_snapshot_is_a_lost_session() {
    // The snapshot already reached the core; if the live subscription then can't open,
    // the session must end as Lost so the supervisor reports Herdr as gone (a Failed
    // end would leave the snapshot's rows up until Herdr came back).
    let (got, _, end) = run_failing(vec![vec![s("agent_list.json"), None]], 1, Some(1));
    assert!(matches!(got[0], Message::WorkspaceSnapshot(Workspace::Herdr, _)));
    assert!(matches!(end, SessionEnd::Lost), "got {end:?}");
}
