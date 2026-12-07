//! Brightness scaling and the blink timeline.

use crate::types::{LightConfig, LightMode, Rgb};

/// Blinks always drop to this level, whatever "Dimmed brightness" is.
pub const BLINK_LOW_PCT: u8 = 15;
/// Length of one blink step.
pub const BLINK_STEP_MS: u64 = 400;
/// Bright, low, bright, low, bright: five steps, then the light settles.
const BLINK_STEPS: u64 = 5;

/// Scales each channel to `pct` percent, rounding to the nearest value.
pub fn scale(rgb: Rgb, pct: u8) -> Rgb {
    // `map` applies the closure to each of the three channels.
    rgb.map(|c| ((c as u32 * pct as u32 + 50) / 100) as u8)
}

/// True if this mode starts with a blink.
pub fn blinks(mode: LightMode) -> bool {
    matches!(mode, LightMode::BlinkThenDim | LightMode::BlinkThenOff)
}

/// True if a status in this mode keeps the light (dimmed) after any blink.
pub fn holds_settled(mode: LightMode) -> bool {
    matches!(mode, LightMode::BlinkThenDim | LightMode::Dim)
}

/// The blink frame `elapsed_ms` after the blink started, or `None` once it is over.
pub fn blink_frame(base: Rgb, cfg: &LightConfig, elapsed_ms: u64) -> Option<Rgb> {
    let step = elapsed_ms / BLINK_STEP_MS;
    if step >= BLINK_STEPS {
        return None;
    }
    let pct = if step.is_multiple_of(2) {
        cfg.max_pct
    } else {
        BLINK_LOW_PCT
    };
    Some(scale(base, pct))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_rounds() {
        assert_eq!(scale([255, 180, 0], 15), [38, 27, 0]);
    }

    #[test]
    fn blink_frames_follow_timeline() {
        let c = LightConfig::default();
        let g = [0, 255, 0];
        assert_eq!(blink_frame(g, &c, 0), Some([0, 255, 0]));
        assert_eq!(blink_frame(g, &c, 400), Some([0, 38, 0]));
        assert_eq!(blink_frame(g, &c, 800), Some([0, 255, 0]));
        assert_eq!(blink_frame(g, &c, 1200), Some([0, 38, 0]));
        assert_eq!(blink_frame(g, &c, 1600), Some([0, 255, 0]));
        assert_eq!(blink_frame(g, &c, 2000), None);
    }

    #[test]
    fn blink_low_is_fixed_15_even_when_dimmed_differs() {
        let c = LightConfig {
            max_pct: 60,
            dimmed_pct: 40,
            ..LightConfig::default()
        };
        assert_eq!(blink_frame([255, 0, 0], &c, 0), Some([153, 0, 0]));
        assert_eq!(blink_frame([255, 0, 0], &c, 400), Some([38, 0, 0]));
    }

    #[test]
    fn mode_predicates() {
        assert!(blinks(LightMode::BlinkThenOff) && !blinks(LightMode::Dim));
        assert!(holds_settled(LightMode::Dim));
        assert!(!holds_settled(LightMode::BlinkThenOff));
        assert!(!holds_settled(LightMode::Off));
    }
}
