mod common;

use aitl_core::*;
use common::*;

fn light_after(c: &mut Core, msg: Message, t: u64) -> Option<Option<Rgb>> {
    c.update(msg, t).into_iter().find_map(|e| match e {
        Effect::Light(l) => Some(l),
        _ => None,
    })
}

#[test]
fn dimmed_above_max_is_clamped() {
    let c = LightConfig {
        max_pct: 40,
        dimmed_pct: 80,
        ..LightConfig::default()
    }
    .clamped();
    assert_eq!((c.max_pct, c.dimmed_pct), (40, 40));
    let c = LightConfig {
        max_pct: 0,
        dimmed_pct: 0,
        ..LightConfig::default()
    }
    .clamped();
    assert_eq!(c.max_pct, 1);
    let c = LightConfig {
        max_pct: 250,
        ..LightConfig::default()
    }
    .clamped();
    assert_eq!(c.max_pct, 100);
}

#[test]
fn core_new_clamps_config() {
    let cfg = Config {
        light: LightConfig {
            max_pct: 40,
            dimmed_pct: 80,
            ..LightConfig::default()
        },
        ..Config::default()
    };
    let mut c = Core::new(cfg);
    // Working settles at dimmed, clamped to 40%: 255*0.4=102, 180*0.4=72.
    assert_eq!(
        light_after(&mut c, hook("s1", "a", Status::Working, None), 0),
        Some(Some([102, 72, 0]))
    );
}

#[test]
fn changing_done_to_off_updates_settled_light() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "a", Status::Done, None), 0);
    c.update(Message::Tick, 2_000);
    let off = Config {
        light: LightConfig {
            done: LightMode::Off,
            ..LightConfig::default()
        },
        ..Config::default()
    };
    assert_eq!(
        light_after(&mut c, Message::SetConfig(off), 2_100),
        Some(None)
    );
}

#[test]
fn changing_dimmed_brightness_updates_settled_light() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "a", Status::Working, None), 0);
    let dim30 = Config {
        light: LightConfig {
            dimmed_pct: 30,
            ..LightConfig::default()
        },
        ..Config::default()
    };
    assert_eq!(
        light_after(&mut c, Message::SetConfig(dim30), 10),
        Some(Some([77, 54, 0]))
    );
}

#[test]
fn enabling_herdr_applies_to_new_hook_events_only() {
    let mut c = Core::new(Config::default());
    c.update(
        Message::WorkspaceSnapshot(Workspace::Herdr, vec![pane("p1", Some("claude"), HerdrStatus::Working)]),
        0,
    );
    c.update(hook("s1", "a", Status::Working, Some("p1")), 10);
    assert_eq!(c.view().rows.len(), 2);
    c.update(Message::SetConfig(herdr_on()), 20);
    assert_eq!(
        c.view().rows.len(),
        2,
        "already-tracked Claude session stays"
    );
    c.update(hook("s2", "b", Status::Working, Some("p1")), 30);
    assert_eq!(
        c.view().rows.len(),
        2,
        "new hook from a Herdr pane is dropped"
    );
}

#[test]
fn changing_max_brightness_mid_blink_uses_new_level() {
    let mut c = Core::new(Config::default());
    c.update(hook("s1", "a", Status::Done, None), 0);
    let lower = Config { light: LightConfig { max_pct: 60, ..LightConfig::default() }, ..Config::default() };
    // The running blink's current (bright) frame switches to the new max at once: 255 * 0.6 = 153.
    let light = |fx: Vec<Effect>| fx.into_iter().find_map(|e| match e { Effect::Light(l) => l, _ => None });
    assert_eq!(light(c.update(Message::SetConfig(lower), 100)), Some([0, 153, 0]));
    assert_eq!(light(c.update(Message::Tick, 400)), Some([0, 38, 0]), "the low step stays at 15%");
    assert_eq!(light(c.update(Message::Tick, 800)), Some([0, 153, 0]), "later bright steps use the new max");
}
