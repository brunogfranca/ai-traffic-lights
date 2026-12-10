//! The engine: the one owner of `aitl_core::Core`. It applies messages and
//! hands the core's effects to the light, the tray and the popover.

use aitl_core::{Config, Core, Effect, Message, TrayView};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// The popover gets at most one update per this many milliseconds.
const POPOVER_EVERY_MS: u64 = 100;

/// Where the engine's output goes. Real ones drive the light, tray and popover.
pub trait Sinks: Send {
    fn light(&mut self, rgb: Option<[u8; 3]>);
    fn tray(&mut self, view: &TrayView);
    fn popover(&mut self, view: &TrayView);
    /// A session started needing you or finished: play its sound, if one is set.
    fn alert(&mut self, _status: aitl_core::Status) {}
}

pub enum Input {
    Core(Message),
    Quit,
}

pub struct Engine<S: Sinks> {
    core: Core,
    pub sinks: S,
    /// When the core asked to be ticked.
    wake: Option<u64>,
    last_popover_ms: Option<u64>,
    /// The newest view not yet sent to the popover (coalescing).
    pending_popover: Option<TrayView>,
}

impl<S: Sinks> Engine<S> {
    pub fn new(config: Config, sinks: S) -> Self {
        Engine { core: Core::new(config), sinks, wake: None, last_popover_ms: None, pending_popover: None }
    }

    /// Applies one message at time `now` and dispatches the effects.
    pub fn handle(&mut self, msg: Message, now: u64) {
        if matches!(msg, Message::Tick) {
            self.wake = None; // that wake-up is being served
        }
        for effect in self.core.update(msg, now) {
            match effect {
                Effect::Light(rgb) => self.sinks.light(rgb),
                Effect::WakeAt(t) => self.wake = Some(t),
                Effect::Alert(status) => self.sinks.alert(status),
                Effect::Tray(view) => {
                    self.sinks.tray(&view);
                    self.queue_popover(view, now);
                }
            }
        }
    }

    fn queue_popover(&mut self, view: TrayView, now: u64) {
        let due = self.last_popover_ms.is_none_or(|t| now >= t + POPOVER_EVERY_MS);
        if due {
            self.sinks.popover(&view);
            self.last_popover_ms = Some(now);
            self.pending_popover = None;
        } else {
            self.pending_popover = Some(view);
        }
    }

    /// The earliest time something must happen without new input.
    pub fn next_deadline(&self) -> Option<u64> {
        let popover = self.pending_popover.as_ref().and(self.last_popover_ms).map(|t| t + POPOVER_EVERY_MS);
        [self.wake, popover].into_iter().flatten().min()
    }

    /// Serves whatever is due at `now`: the core's wake-up and/or a coalesced popover update.
    pub fn on_deadline(&mut self, now: u64) {
        if self.wake.is_some_and(|w| w <= now) {
            self.handle(Message::Tick, now);
        }
        if let (Some(view), Some(t)) = (self.pending_popover.take(), self.last_popover_ms) {
            if now >= t + POPOVER_EVERY_MS {
                self.sinks.popover(&view);
                self.last_popover_ms = Some(now);
            } else {
                self.pending_popover = Some(view);
            }
        }
    }
}

/// The longest single wait while a wake-up is pending (see `wait_for`).
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// How long to wait for input: `None` = until input arrives; zero if the deadline has passed.
/// Capped at `MAX_WAIT`: on macOS the timeout's clock stops while the Mac sleeps, so a long
/// wait could fire long after its wall-clock deadline. Capped, the loop re-checks the wall
/// clock at least every 30 s and serves whatever became due (cheap: no I/O, no redraw).
pub fn wait_for(deadline: Option<u64>, now: u64) -> Option<Duration> {
    deadline.map(|d| Duration::from_millis(d.saturating_sub(now)).min(MAX_WAIT))
}

/// The engine loop: runs until `Input::Quit` or the channel closes.
pub fn run_engine(config: Config, rx: Receiver<Input>, sinks: impl Sinks, clock: impl Fn() -> u64) {
    let mut engine = Engine::new(config, sinks);
    engine.handle(Message::Tick, clock()); // announce the initial (quiet) state
    loop {
        let input = match wait_for(engine.next_deadline(), clock()) {
            Some(d) => match rx.recv_timeout(d) {
                Ok(i) => Some(i),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(i) => Some(i),
                Err(_) => return,
            },
        };
        match input {
            Some(Input::Quit) => return,
            Some(Input::Core(msg)) => engine.handle(msg, clock()),
            None => engine.on_deadline(clock()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aitl_core::{Config, HookEvent, HookKind, Message, Status, TrayView};
    use std::sync::mpsc;
    use std::time::Duration;

    #[derive(Default)]
    struct Fake { lights: Vec<Option<[u8; 3]>>, trays: Vec<TrayView>, popovers: Vec<TrayView> }
    impl Sinks for Fake {
        fn light(&mut self, rgb: Option<[u8; 3]>) { self.lights.push(rgb); }
        fn tray(&mut self, view: &TrayView) { self.trays.push(view.clone()); }
        fn popover(&mut self, view: &TrayView) { self.popovers.push(view.clone()); }
    }

    fn hook(id: &str, st: Status) -> Message {
        Message::Hook(HookEvent { session_id: id.into(), project: "proj".into(), kind: HookKind::Status(st), workspaces: vec![], tool: None })
    }

    #[test]
    fn hook_message_reaches_tray_and_light() {
        let mut e = Engine::new(Config::default(), Fake::default());
        e.handle(hook("s1", Status::Working), 0);
        assert_eq!(e.sinks.lights.last(), Some(&Some([38, 27, 0])));
        assert_eq!(e.sinks.trays.last().unwrap().rows.len(), 1);
        assert_eq!(e.sinks.popovers.len(), 1);
    }

    #[test]
    fn long_waits_are_capped_so_sleep_cannot_delay_a_wake() {
        // macOS doesn't count sleep in recv_timeout's clock, so a 10-minute wait across
        // a 2-hour sleep would fire 10 awake-minutes later; capped, the engine re-checks
        // the wall clock at least every 30 s.
        assert_eq!(wait_for(Some(600_000), 0), Some(MAX_WAIT));
        assert_eq!(MAX_WAIT, Duration::from_secs(30));
        assert_eq!(wait_for(Some(5_000), 0), Some(Duration::from_secs(5)), "short waits are unchanged");
        assert_eq!(wait_for(None, 0), None, "nothing pending: wait for input only");
    }

    #[test]
    fn wake_at_produces_ticks_and_blink_frames() {
        let mut e = Engine::new(Config::default(), Fake::default());
        e.handle(hook("s1", Status::Done), 0);
        while let Some(d) = e.next_deadline() {
            if d > 2_000 { break; }
            e.on_deadline(d);
        }
        let greens: Vec<u8> = e.sinks.lights.iter().map(|l| l.map(|c| c[1]).unwrap_or(0)).collect();
        assert_eq!(greens, vec![255, 38, 255, 38, 255, 38]);
    }

    #[test]
    fn wake_at_in_the_past_ticks_immediately() {
        let mut e = Engine::new(Config::default(), Fake::default());
        e.handle(hook("s1", Status::Done), 0);
        assert_eq!(wait_for(e.next_deadline(), 5_000), Some(Duration::ZERO), "past deadline: no waiting");
        e.on_deadline(5_000);
        assert_eq!(e.sinks.lights.last(), Some(&Some([0, 38, 0])), "settled at once");
    }

    #[test]
    fn popover_updates_are_coalesced_and_end_on_latest() {
        let mut e = Engine::new(Config::default(), Fake::default());
        for i in 0..50u64 {
            e.handle(hook(&format!("s{i}"), Status::Working), i * 20);
            while let Some(d) = e.next_deadline().filter(|d| *d <= i * 20) { e.on_deadline(d); }
        }
        while let Some(d) = e.next_deadline() {
            if d > 2_000 { break; }
            e.on_deadline(d);
        }
        assert!(e.sinks.popovers.len() <= 11, "{} popover updates", e.sinks.popovers.len());
        assert_eq!(e.sinks.popovers.last().unwrap().rows.len(), 50, "ends on the latest view");
        assert_eq!(e.sinks.trays.last().unwrap().rows.len(), 50);
    }

    #[test]
    fn idle_engine_does_not_spin() {
        let mut e = Engine::new(Config::default(), Fake::default());
        e.handle(Message::Tick, 0);
        assert_eq!(e.next_deadline(), None, "nothing to wake up for");
        assert_eq!(wait_for(None, 0), None, "wait without timeout");
    }

    #[test]
    fn quit_stops_the_loop() {
        let (tx, rx) = mpsc::channel();
        let h = std::thread::spawn(move || run_engine(Config::default(), rx, Fake::default(), || 0));
        tx.send(Input::Quit).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(h.is_finished());
    }
}
