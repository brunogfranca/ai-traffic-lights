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

/// A relay may (re)start only while its distro is running: launching
/// `wsl.exe -d` for a stopped distro would boot it.
pub fn may_launch(distro: &str, running: &[String]) -> bool {
    running.iter().any(|d| d == distro)
}

/// Herdr runs in one distro only (the first selected): several distros would
/// overwrite each other's Herdr rows and pane ids can collide.
pub fn herdr_distro(selected: &[String]) -> Option<&str> {
    selected.first().map(String::as_str)
}

#[cfg(windows)]
pub use windows_impl::supervise_wsl;

#[cfg(windows)]
mod windows_impl {
    use super::{herdr_distro, may_launch, plan};
    use crate::herdr::session::{run_session, SessionEnd};
    use crate::herdr::supervisor::backoff;
    use crate::herdr_app::protocol::{qualify, View};
    use crate::wire::{decode, to_message};
    use crate::wsl::distros::list_running;
    use crate::wsl::mux::{launcher_args, relay_core_id, spawn_relay};
    use aitl_core::{Message, Workspace};
    use std::collections::HashMap;
    use std::os::windows::process::CommandExt;
    use std::process::Child;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const POLL: Duration = Duration::from_secs(30);

    /// A running relay thread: `stop` asks it to end, `exited` says it has.
    struct Relay {
        stop: Arc<AtomicBool>,
        exited: Arc<AtomicBool>,
    }

    /// Every 30 s: list running distros and start/stop relays to match `selected`.
    /// `herdr` says whether Herdr sessions run (only in the first selected distro).
    /// `view` is shared with the Herdr app source: each relay adds its distro's
    /// core id to "this computer" and hook lines are matched to Herdr app terminals.
    pub fn supervise_wsl(selected: Arc<Mutex<Vec<String>>>, herdr: Arc<AtomicBool>, view: Arc<Mutex<View>>, out: Sender<Message>, stop: Arc<AtomicBool>) {
        let mut active: HashMap<String, Relay> = HashMap::new();
        while !stop.load(Ordering::SeqCst) {
            // A relay thread that ended (its distro stopped) can be started again later.
            active.retain(|_, r| !r.exited.load(Ordering::SeqCst));
            let running = list_running().unwrap_or_default();
            let sel = selected.lock().map(|s| s.clone()).unwrap_or_default();
            let names: Vec<String> = active.keys().cloned().collect();
            let p = plan(&sel, &running, &names);
            for d in p.stop {
                if let Some(r) = active.remove(&d) {
                    r.stop.store(true, Ordering::SeqCst);
                }
            }
            for d in p.start {
                let relay = Relay { stop: Arc::new(AtomicBool::new(false)), exited: Arc::new(AtomicBool::new(false)) };
                let (st, ex) = (relay.stop.clone(), relay.exited.clone());
                let use_herdr = herdr_distro(&sel) == Some(d.as_str());
                active.insert(d.clone(), relay);
                let (out, herdr, view) = (out.clone(), herdr.clone(), view.clone());
                std::thread::spawn(move || {
                    run_distro(&d, use_herdr, herdr, view, out, st);
                    ex.store(true, Ordering::SeqCst);
                });
            }
            sleep_until(POLL, || stop.load(Ordering::SeqCst));
        }
        for r in active.values() {
            r.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Sleeps up to `d` in 200 ms steps; returns early once `done()` is true.
    fn sleep_until(d: Duration, mut done: impl FnMut() -> bool) {
        let steps = (d.as_millis() / 200).max(1);
        for _ in 0..steps {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn exited(child: &mut Child) -> bool {
        !matches!(child.try_wait(), Ok(None))
    }

    /// Keeps one relay alive for `distro` until `stop` or until the distro stops
    /// running (then returns, so it is never booted). Forwards hooks and, if
    /// `use_herdr`, runs Herdr sessions while `herdr` is on.
    fn run_distro(distro: &str, use_herdr: bool, herdr: Arc<AtomicBool>, view: Arc<Mutex<View>>, out: Sender<Message>, stop: Arc<AtomicBool>) {
        let mut attempt = 0;
        while !stop.load(Ordering::SeqCst) {
            if !may_launch(distro, &list_running().unwrap_or_default()) {
                return;
            }
            let mut cmd = std::process::Command::new("wsl.exe");
            cmd.args(launcher_args(distro)).creation_flags(CREATE_NO_WINDOW);
            let Ok((mut mux, mut child)) = spawn_relay(cmd) else {
                sleep_until(backoff(attempt), || stop.load(Ordering::SeqCst));
                attempt += 1;
                continue;
            };
            if mux.wait_ready(Duration::from_secs(15)) {
                attempt = 0;
                // This distro's herdr-core id (if the Herdr app runs here): it
                // counts as "this computer" and maps hooks to Herdr app terminals.
                // Asked again every 30 s until known: the Herdr app may start its
                // WSL core after this relay (otherwise hooks would count twice).
                let core: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
                let mut core_asked: Option<std::time::Instant> = None;
                let learn_core = |mux: &mut crate::wsl::mux::MuxTransport, asked: &mut Option<std::time::Instant>| {
                    if core.lock().map(|c| c.is_some()).unwrap_or(true) || asked.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                        return;
                    }
                    *asked = Some(std::time::Instant::now());
                    if let Some(id) = relay_core_id(mux) {
                        if let Ok(mut v) = view.lock() {
                            if !v.local_core_ids.contains(&id) {
                                v.local_core_ids.push(id.clone());
                            }
                        }
                        if let Ok(mut c) = core.lock() {
                            *c = Some(id);
                        }
                    }
                };
                learn_core(&mut mux, &mut core_asked);
                if let Some(hooks) = mux.take_hooks() {
                    let (out, view, core) = (out.clone(), view.clone(), core.clone());
                    std::thread::spawn(move || {
                        for line in hooks {
                            if let Some(h) = decode(&line) {
                                let msg = to_message(h, |t| {
                                    let c = core.lock().ok()?.clone()?;
                                    let v = view.lock().ok()?;
                                    qualify(&v, &c, t)
                                });
                                let _ = out.send(msg);
                            }
                        }
                    });
                }
                let mut herdr_attempt = 0;
                let mut lost = false;
                while !stop.load(Ordering::SeqCst) && !exited(&mut child) {
                    learn_core(&mut mux, &mut core_asked);
                    if !use_herdr || !herdr.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(200));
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
                        // Like the Unix supervisor: only report Herdr gone if reconnecting fails.
                        SessionEnd::Lost => {
                            lost = true;
                            herdr_attempt = 0;
                        }
                        SessionEnd::Failed(_) => {
                            if std::mem::take(&mut lost) {
                                let _ = out.send(Message::WorkspaceDisconnected(Workspace::Herdr));
                            }
                        }
                    }
                    // Wake early if stopping or the relay died, so hooks aren't lost for long.
                    sleep_until(backoff(herdr_attempt), || stop.load(Ordering::SeqCst) || exited(&mut child));
                    herdr_attempt += 1;
                }
                if lost {
                    let _ = out.send(Message::WorkspaceDisconnected(Workspace::Herdr));
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if !stop.load(Ordering::SeqCst) {
                sleep_until(backoff(attempt), || stop.load(Ordering::SeqCst));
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
    fn relay_restarts_only_while_its_distro_runs() {
        assert!(may_launch("A", &v(&["A"])));
        assert!(!may_launch("A", &v(&[])), "restarting a stopped distro would boot it");
    }

    #[test]
    fn herdr_runs_in_the_first_selected_distro_only() {
        assert_eq!(herdr_distro(&v(&["A", "B"])), Some("A"));
        assert_eq!(herdr_distro(&v(&[])), None);
    }

    #[test]
    fn plan_keeps_running_relays() {
        let p = plan(&v(&["A"]), &v(&["A"]), &v(&["A"]));
        assert_eq!(p, RelayPlan { start: v(&[]), stop: v(&[]) });
    }
}
