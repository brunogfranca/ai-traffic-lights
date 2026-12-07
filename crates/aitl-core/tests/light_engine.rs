mod common;

use aitl_core::*;
use common::*;

/// Drives a core and remembers the light the shell would currently show.
struct Rig {
    core: Core,
    light: Option<Rgb>,
}

impl Rig {
    fn new(config: Config) -> Rig {
        Rig {
            core: Core::new(config),
            light: None,
        }
    }
    fn send(&mut self, msg: Message, t: u64) -> Vec<Effect> {
        let fx = self.core.update(msg, t);
        for e in &fx {
            if let Effect::Light(l) = e {
                self.light = *l;
            }
        }
        fx
    }
    fn at(&mut self, t: u64) -> Option<Rgb> {
        self.send(Message::Tick, t);
        self.light
    }
}

fn lights(fx: &[Effect]) -> usize {
    fx.iter().filter(|e| matches!(e, Effect::Light(_))).count()
}

fn with_done(mode: LightMode) -> Config {
    Config {
        light: LightConfig {
            done: mode,
            ..LightConfig::default()
        },
        ..Config::default()
    }
}

#[test]
fn done_blinks_then_settles_dim_green() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Done, None), 0);
    assert_eq!(r.light, Some([0, 255, 0]));
    assert_eq!(r.at(400), Some([0, 38, 0]));
    assert_eq!(r.at(800), Some([0, 255, 0]));
    assert_eq!(r.at(1200), Some([0, 38, 0]));
    assert_eq!(r.at(1600), Some([0, 255, 0]));
    assert_eq!(r.at(2000), Some([0, 38, 0]));
}

#[test]
fn working_is_dim_without_blink() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Working, None), 0);
    assert_eq!(r.light, Some([38, 27, 0]));
    assert_eq!(lights(&r.send(Message::Tick, 400)), 0);
}

#[test]
fn owner_example_settles_back_on_red() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "one", Status::Working, None), 0);
    r.send(hook("s2", "two", Status::Working, None), 0);
    assert_eq!(r.light, Some([38, 27, 0]));
    r.send(hook("s1", "one", Status::Blocked, None), 1_000);
    assert_eq!(r.light, Some([255, 0, 0]));
    assert_eq!(r.at(3_000), Some([38, 0, 0]));
    r.send(hook("s2", "two", Status::Done, None), 5_000);
    assert_eq!(r.light, Some([0, 255, 0]));
    assert_eq!(r.at(5_400), Some([0, 38, 0]));
    assert_eq!(r.at(7_000), Some([38, 0, 0]));
}

#[test]
fn newer_transition_cancels_running_blink() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Blocked, None), 0);
    r.send(hook("s2", "b", Status::Done, None), 1_000);
    assert_eq!(r.light, Some([0, 255, 0]));
    assert_eq!(r.at(1_400), Some([0, 38, 0]));
}

#[test]
fn same_session_same_status_does_not_reblink() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Done, None), 0);
    r.at(2_000);
    assert_eq!(
        lights(&r.send(hook("s1", "a", Status::Done, None), 3_000)),
        0
    );
}

#[test]
fn second_session_entering_done_blinks_again() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Done, None), 0);
    r.at(2_000);
    r.send(hook("s2", "b", Status::Done, None), 3_000);
    assert_eq!(r.light, Some([0, 255, 0]));
}

#[test]
fn blink_then_off_hands_light_to_next_state() {
    let mut r = Rig::new(with_done(LightMode::BlinkThenOff));
    r.send(hook("s1", "a", Status::Working, None), 0);
    r.send(hook("s2", "b", Status::Done, None), 0);
    assert_eq!(r.light, Some([0, 255, 0]));
    assert_eq!(r.at(2_000), Some([38, 27, 0]));
}

#[test]
fn off_mode_never_lights() {
    let mut r = Rig::new(with_done(LightMode::Off));
    r.send(hook("s1", "a", Status::Done, None), 0);
    assert_eq!(r.light, None);
    assert_eq!(r.at(400), None);
}

#[test]
fn acknowledged_blocked_does_not_hold_light() {
    let mut r = Rig::new(Config::default());
    r.send(hook("b", "blk", Status::Blocked, None), 0);
    r.send(hook("w", "wrk", Status::Working, None), 0);
    assert_eq!(r.at(2_000), Some([38, 0, 0]));
    r.send(Message::DismissAll, 2_100);
    assert_eq!(r.light, Some([38, 27, 0]));
}

#[test]
fn dismiss_cancels_running_blink() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Done, None), 0);
    r.send(Message::DismissAll, 500);
    assert_eq!(r.light, None);
}

#[test]
fn identical_hook_flood_emits_no_extra_light_effects() {
    let mut c = Core::new(Config::default());
    let total: usize = (0..50)
        .map(|t| lights(&c.update(hook("s1", "a", Status::Working, None), t)))
        .sum();
    assert_eq!(total, 1);
}

#[test]
fn early_late_and_duplicate_ticks_land_on_correct_frame() {
    let mut r = Rig::new(Config::default());
    r.send(hook("s1", "a", Status::Done, None), 0);
    assert_eq!(lights(&r.send(Message::Tick, 399)), 0);
    assert_eq!(r.light, Some([0, 255, 0]));
    assert_eq!(r.at(1_250), Some([0, 38, 0]));
    assert_eq!(lights(&r.send(Message::Tick, 1_250)), 0);
}

#[test]
fn wake_at_points_to_next_blink_step() {
    let mut c = Core::new(Config::default());
    let fx = c.update(hook("s1", "a", Status::Done, None), 0);
    assert!(fx.contains(&Effect::WakeAt(400)), "{fx:?}");
    let fx = c.update(Message::Tick, 400);
    assert!(fx.contains(&Effect::WakeAt(800)), "{fx:?}");
}
