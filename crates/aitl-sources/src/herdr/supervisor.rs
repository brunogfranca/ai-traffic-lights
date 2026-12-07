//! Keeps a Herdr session running: reconnect with backoff.

use super::session::{run_session, HerdrTransport, SessionEnd};
use aitl_core::{Message, Workspace};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 1, 2, 4, 8, 16, then 30 seconds.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_secs((1u64 << attempt.min(5)).min(30))
}

/// A session that lasted this long counts as healthy: the next retry starts fast again.
const HEALTHY: Duration = Duration::from_secs(30);

/// Runs Herdr CLI sessions until `stop` (see `supervise_with`).
pub fn supervise(
    make: impl FnMut() -> Box<dyn HerdrTransport>,
    out: Sender<Message>,
    stop: Arc<AtomicBool>,
    sleep: impl Fn(Duration),
) {
    supervise_with(make, run_session, Workspace::Herdr, out, stop, sleep)
}

/// Runs `session` until `stop`, reconnecting with backoff. Sends
/// `WorkspaceDisconnected(workspace)` once when a lost session can't be
/// re-established (never while the workspace manager was simply not running).
/// `sleep` is injected for tests.
pub fn supervise_with(
    mut make: impl FnMut() -> Box<dyn HerdrTransport>,
    mut session: impl FnMut(&mut dyn HerdrTransport, &Sender<Message>, &AtomicBool) -> SessionEnd,
    workspace: Workspace,
    out: Sender<Message>,
    stop: Arc<AtomicBool>,
    sleep: impl Fn(Duration),
) {
    let mut attempt = 0;
    // After a lost session we wait for the next attempt: if the manager is back,
    // its snapshot reconciles rows (keeping dismissals, so nothing re-blinks);
    // only if that attempt fails do we tell the core it is gone.
    let mut lost = false;
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let mut transport = make();
        match session(transport.as_mut(), &out, &stop) {
            SessionEnd::Stopped => return,
            SessionEnd::Lost => {
                lost = true;
                if started.elapsed() >= HEALTHY {
                    attempt = 0;
                }
            }
            SessionEnd::Failed(_) => {
                if std::mem::take(&mut lost) {
                    let _ = out.send(Message::WorkspaceDisconnected(workspace));
                }
            }
        }
        if stop.load(Ordering::SeqCst) {
            return;
        }
        sleep(backoff(attempt));
        attempt += 1;
    }
}
