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

/// Runs Herdr sessions until `stop`. Sends `HerdrDisconnected` once when a lost
/// session can't be re-established (never while Herdr was simply not running).
/// `sleep` is injected for tests.
pub fn supervise(
    mut make: impl FnMut() -> Box<dyn HerdrTransport>,
    out: Sender<Message>,
    stop: Arc<AtomicBool>,
    sleep: impl Fn(Duration),
) {
    let mut attempt = 0;
    // After a lost session we wait for the next attempt: if Herdr is back, its
    // snapshot reconciles rows (keeping dismissals, so nothing re-blinks); only
    // if that attempt fails do we tell the core Herdr is gone.
    let mut lost = false;
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let mut transport = make();
        match run_session(transport.as_mut(), &out, &stop) {
            SessionEnd::Stopped => return,
            SessionEnd::Lost => {
                lost = true;
                if started.elapsed() >= HEALTHY {
                    attempt = 0;
                }
            }
            SessionEnd::Failed(_) => {
                if std::mem::take(&mut lost) {
                    let _ = out.send(Message::WorkspaceDisconnected(Workspace::Herdr));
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
