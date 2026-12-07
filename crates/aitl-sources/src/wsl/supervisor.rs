//! Starts and stops one relay per selected, running WSL distro.

/// What to change so relays run exactly for selected distros that are running.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelayPlan {
    pub start: Vec<String>,
    pub stop: Vec<String>,
}

/// start = (selected ∩ running) − active; stop = active − (selected ∩ running).
/// A distro that isn't running is never started: that would boot WSL.
pub fn plan(selected: &[String], running: &[String], active: &[String]) -> RelayPlan {
    let wanted: Vec<&String> = selected.iter().filter(|d| running.contains(d)).collect();
    RelayPlan {
        start: wanted.iter().filter(|d| !active.contains(d)).map(|d| d.to_string()).collect(),
        stop: active.iter().filter(|d| !wanted.contains(d)).cloned().collect(),
    }
}

#[cfg(windows)]
pub use windows_impl::supervise_wsl;

#[cfg(windows)]
mod windows_impl {
    use super::plan;
    use crate::herdr::session::{run_session, SessionEnd};
    use crate::herdr::supervisor::backoff;
    use crate::wire::decode;
    use crate::wsl::distros::list_running;
    use crate::wsl::mux::{launcher_args, spawn_relay};
    use aitl_core::Message;
    use std::collections::HashMap;
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const POLL: Duration = Duration::from_secs(30);

    /// Every 30 s: list running distros and start/stop relays to match `selected`.
    /// `herdr` says whether Herdr sessions should run through each relay.
    pub fn supervise_wsl(selected: Arc<Mutex<Vec<String>>>, herdr: Arc<AtomicBool>, out: Sender<Message>, stop: Arc<AtomicBool>) {
        let mut active: HashMap<String, Arc<AtomicBool>> = HashMap::new();
        while !stop.load(Ordering::SeqCst) {
            let running = list_running().unwrap_or_default();
            let sel = selected.lock().map(|s| s.clone()).unwrap_or_default();
            let names: Vec<String> = active.keys().cloned().collect();
            let p = plan(&sel, &running, &names);
            for d in p.stop {
                if let Some(flag) = active.remove(&d) {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            for d in p.start {
                let flag = Arc::new(AtomicBool::new(false));
                active.insert(d.clone(), flag.clone());
                let (out, herdr) = (out.clone(), herdr.clone());
                std::thread::spawn(move || run_distro(d, herdr, out, flag));
            }
            // Sleep in short steps so `stop` is noticed quickly.
            for _ in 0..(POLL.as_millis() / 200) {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        for flag in active.values() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Keeps one relay alive for `distro` until `stop`; forwards hooks and runs Herdr sessions.
    fn run_distro(distro: String, herdr: Arc<AtomicBool>, out: Sender<Message>, stop: Arc<AtomicBool>) {
        let mut attempt = 0;
        while !stop.load(Ordering::SeqCst) {
            let mut cmd = std::process::Command::new("wsl.exe");
            cmd.args(launcher_args(&distro)).creation_flags(CREATE_NO_WINDOW);
            let Ok((mut mux, mut child)) = spawn_relay(cmd) else {
                std::thread::sleep(backoff(attempt));
                attempt += 1;
                continue;
            };
            if mux.wait_ready(Duration::from_secs(15)) {
                attempt = 0;
                if let Some(hooks) = mux.take_hooks() {
                    let out = out.clone();
                    std::thread::spawn(move || {
                        for line in hooks {
                            if let Some(h) = decode(&line) {
                                let _ = out.send(h.into());
                            }
                        }
                    });
                }
                let mut herdr_attempt = 0;
                while !stop.load(Ordering::SeqCst) && matches!(child.try_wait(), Ok(None)) {
                    if !herdr.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                    // The session stops when the app stops this relay or Herdr is turned off.
                    let session_stop = Arc::new(AtomicBool::new(false));
                    let (ss, st, hd) = (session_stop.clone(), stop.clone(), herdr.clone());
                    std::thread::spawn(move || {
                        while !ss.load(Ordering::SeqCst) {
                            if st.load(Ordering::SeqCst) || !hd.load(Ordering::SeqCst) {
                                ss.store(true, Ordering::SeqCst);
                            }
                            std::thread::sleep(Duration::from_millis(200));
                        }
                    });
                    let end = run_session(&mut mux, &out, &session_stop);
                    session_stop.store(true, Ordering::SeqCst);
                    match end {
                        SessionEnd::Stopped => continue, // re-checks `stop` and `herdr` above
                        SessionEnd::Lost => {
                            let _ = out.send(Message::HerdrDisconnected);
                            herdr_attempt = 0;
                        }
                        SessionEnd::Failed(_) => {}
                    }
                    std::thread::sleep(backoff(herdr_attempt));
                    herdr_attempt += 1;
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if !stop.load(Ordering::SeqCst) {
                std::thread::sleep(backoff(attempt));
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plan_never_starts_a_stopped_distro() {
        let p = plan(&v(&["A", "B"]), &v(&["A"]), &v(&[]));
        assert_eq!(p, RelayPlan { start: v(&["A"]), stop: v(&[]) });
    }

    #[test]
    fn plan_stops_relays_for_distros_that_stopped_or_were_deselected() {
        let p = plan(&v(&["A"]), &v(&["A", "C"]), &v(&["A", "B", "C"]));
        assert_eq!(p, RelayPlan { start: v(&[]), stop: v(&["B", "C"]) });
    }

    #[test]
    fn plan_keeps_running_relays() {
        let p = plan(&v(&["A"]), &v(&["A"]), &v(&["A"]));
        assert_eq!(p, RelayPlan { start: v(&[]), stop: v(&[]) });
    }
}
