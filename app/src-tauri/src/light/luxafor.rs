//! Luxafor Flag: report format, reconnects, and the "Luxafor app also running" warning.

use serde::Serialize;
use std::time::{Duration, Instant};

/// How often to retry opening the light when it isn't connected.
const REOPEN_EVERY: Duration = Duration::from_secs(1);
/// How often to rewrite the current colour while connected: on Windows a
/// replugged light is only noticed when something is written.
const REWRITE_EVERY: Duration = Duration::from_secs(1);
/// How often to check whether the Luxafor desktop app is running.
const APP_CHECK_EVERY: Duration = Duration::from_secs(10);

/// The 9-byte colour report. The leading 0x00 report id is required on
/// Windows and harmless on macOS, so it is always sent (spike finding).
pub fn report(rgb: Option<[u8; 3]>) -> [u8; 9] {
    let [r, g, b] = rgb.unwrap_or([0, 0, 0]);
    [0x00, 0x01, 0xFF, r, g, b, 0, 0, 0]
}

/// An open light. A successful write proves nothing on Windows; an error means "gone".
pub trait HidDevice: Send {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize>;
}

/// Finds and opens the light.
pub trait HidOpener: Send {
    fn open(&mut self) -> std::io::Result<Box<dyn HidDevice>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LightStatus {
    Connected,
    NotConnected,
    /// Connected, but the Luxafor desktop app is running too: colours would fight.
    AlsoControlledByLuxaforApp,
}

pub struct Luxafor<O: HidOpener> {
    opener: O,
    device: Option<Box<dyn HidDevice>>,
    /// The colour the light should show (`None` until first asked); replayed after a reconnect.
    latest: Option<Option<[u8; 3]>>,
    last_open_try: Option<Instant>,
    last_write: Option<Instant>,
    last_app_check: Option<Instant>,
    app_running: bool,
    clock: Box<dyn Fn() -> Instant + Send>,
    luxafor_app_running: Box<dyn Fn() -> bool + Send>,
}

impl<O: HidOpener> Luxafor<O> {
    pub fn new(opener: O, clock: Box<dyn Fn() -> Instant + Send>, luxafor_app_running: Box<dyn Fn() -> bool + Send>) -> Self {
        Luxafor { opener, device: None, latest: None, last_open_try: None, last_write: None, last_app_check: None, app_running: false, clock, luxafor_app_running }
    }

    /// Shows `rgb` (None = off) now if connected; otherwise as soon as it reconnects.
    pub fn set(&mut self, rgb: Option<[u8; 3]>) {
        self.latest = Some(rgb);
        self.write_latest();
    }

    fn write_latest(&mut self) {
        let Some(rgb) = self.latest else { return };
        self.last_write = Some((self.clock)());
        if let Some(dev) = self.device.as_mut() {
            if dev.write(&report(rgb)).is_err() {
                self.device = None; // unplugged: reopen in `poll`
            }
        }
    }

    /// Call often (every ~200 ms): reopens a missing light at most once a second
    /// and checks for the Luxafor app every 10 s.
    pub fn poll(&mut self) {
        let now = (self.clock)();
        if self.device.is_none() && self.last_open_try.is_none_or(|t| now.duration_since(t) >= REOPEN_EVERY) {
            self.last_open_try = Some(now);
            if let Ok(dev) = self.opener.open() {
                self.device = Some(dev);
                self.write_latest();
            }
        }
        if self.device.is_some() && self.last_write.is_some_and(|t| now.duration_since(t) >= REWRITE_EVERY) {
            self.write_latest(); // a dead handle shows up here, then reopens next poll
        }
        if self.last_app_check.is_none_or(|t| now.duration_since(t) >= APP_CHECK_EVERY) {
            self.last_app_check = Some(now);
            self.app_running = (self.luxafor_app_running)();
        }
    }

    /// The Settings "Test" button: red, green, yellow (1 s each, full
    /// brightness), then back to the current colour. `sleep` is injected for tests.
    pub fn play_test(&mut self, sleep: impl Fn(Duration)) {
        let current = self.latest;
        for rgb in [[255, 0, 0], [0, 255, 0], [255, 180, 0]] {
            self.latest = Some(Some(rgb));
            self.write_latest();
            sleep(Duration::from_secs(1));
        }
        self.latest = current;
        self.write_latest();
    }

    pub fn status(&self) -> LightStatus {
        match (self.device.is_some(), self.app_running) {
            (false, _) => LightStatus::NotConnected,
            (true, true) => LightStatus::AlsoControlledByLuxaforApp,
            (true, false) => LightStatus::Connected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct State { plugged: bool, writes: Vec<[u8; 9]>, opens: usize, fail_next_write: bool }

    struct FakeDev(Arc<Mutex<State>>);
    impl HidDevice for FakeDev {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let mut s = self.0.lock().unwrap();
            if !s.plugged || std::mem::take(&mut s.fail_next_write) {
                return Err(std::io::Error::other("Device is disconnected"));
            }
            s.writes.push(buf.try_into().unwrap());
            Ok(buf.len())
        }
    }

    struct FakeOpener(Arc<Mutex<State>>);
    impl HidOpener for FakeOpener {
        fn open(&mut self) -> std::io::Result<Box<dyn HidDevice>> {
            let mut s = self.0.lock().unwrap();
            s.opens += 1;
            if s.plugged { Ok(Box::new(FakeDev(self.0.clone()))) } else { Err(std::io::Error::other("No HID devices")) }
        }
    }

    type Rig = (Luxafor<FakeOpener>, Arc<Mutex<State>>, Arc<Mutex<Instant>>, Arc<Mutex<bool>>);

    fn rig(plugged: bool) -> Rig {
        let st = Arc::new(Mutex::new(State { plugged, ..State::default() }));
        let now = Arc::new(Mutex::new(Instant::now()));
        let app = Arc::new(Mutex::new(false));
        let (n, a) = (now.clone(), app.clone());
        let lux = Luxafor::new(FakeOpener(st.clone()), Box::new(move || *n.lock().unwrap()), Box::new(move || *a.lock().unwrap()));
        (lux, st, now, app)
    }

    fn advance(now: &Arc<Mutex<Instant>>, ms: u64) {
        let mut n = now.lock().unwrap();
        *n += Duration::from_millis(ms);
    }

    fn colours(st: &Arc<Mutex<State>>) -> Vec<[u8; 3]> {
        st.lock().unwrap().writes.iter().map(|w| [w[3], w[4], w[5]]).collect()
    }

    #[test]
    fn report_has_leading_report_id() {
        assert_eq!(report(Some([1, 2, 3])), [0, 1, 0xFF, 1, 2, 3, 0, 0, 0]);
        assert_eq!(&report(None)[3..6], &[0, 0, 0]);
    }

    #[test]
    fn write_error_drops_handle_and_reopen_rewrites_latest_colour() {
        let (mut lux, st, now, _) = rig(true);
        lux.poll();
        lux.set(Some([255, 0, 0]));
        st.lock().unwrap().fail_next_write = true;
        lux.set(Some([0, 255, 0]));
        assert_eq!(lux.status(), LightStatus::NotConnected);
        advance(&now, 1_000);
        lux.poll();
        assert_eq!(colours(&st), vec![[255, 0, 0], [0, 255, 0]]);
        assert_eq!(lux.status(), LightStatus::Connected);
    }

    #[test]
    fn unplugged_while_blinking_resumes_latest_frame() {
        let (mut lux, st, now, _) = rig(true);
        lux.poll();
        lux.set(Some([0, 255, 0]));
        st.lock().unwrap().plugged = false;
        lux.set(Some([0, 38, 0]));
        lux.set(Some([0, 255, 0]));
        advance(&now, 1_000);
        lux.poll(); // still unplugged
        st.lock().unwrap().plugged = true;
        lux.set(Some([0, 38, 0])); // the latest frame while unplugged
        advance(&now, 1_000);
        lux.poll();
        assert_eq!(colours(&st), vec![[0, 255, 0], [0, 38, 0]], "only the latest colour is written after replug");
    }

    #[test]
    fn reopen_is_throttled_to_once_per_second() {
        let (mut lux, st, now, _) = rig(false);
        for _ in 0..5 {
            lux.poll();
            advance(&now, 200);
        }
        assert_eq!(st.lock().unwrap().opens, 1);
        lux.poll();
        assert_eq!(st.lock().unwrap().opens, 2);
    }

    #[test]
    fn settled_colour_is_rewritten_so_a_silent_replug_recovers() {
        let (mut lux, st, now, _) = rig(true);
        lux.poll();
        lux.set(Some([0, 38, 0]));
        // Replugged while settled: the old handle is dead but nothing has written to it yet.
        st.lock().unwrap().fail_next_write = true;
        advance(&now, 1_000);
        lux.poll(); // periodic rewrite finds the dead handle
        advance(&now, 1_000);
        lux.poll(); // reopens and replays the colour
        assert_eq!(colours(&st).last(), Some(&[0, 38, 0]));
        assert!(colours(&st).len() >= 2, "rewritten after the replug: {:?}", colours(&st));
    }

    #[test]
    fn test_sequence_restores_latest_colour() {
        let (mut lux, st, _, _) = rig(true);
        lux.poll();
        lux.set(Some([38, 27, 0]));
        lux.play_test(|_| {});
        assert_eq!(colours(&st), vec![[38, 27, 0], [255, 0, 0], [0, 255, 0], [255, 180, 0], [38, 27, 0]]);
    }

    #[test]
    fn status_reports_luxafor_app() {
        let (mut lux, _, now, app) = rig(true);
        lux.poll();
        *app.lock().unwrap() = true;
        advance(&now, 10_000);
        lux.poll();
        assert_eq!(lux.status(), LightStatus::AlsoControlledByLuxaforApp);
    }
}
