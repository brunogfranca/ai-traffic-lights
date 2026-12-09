//! Sound alerts: which sound plays for an alert, and the player that plays it.

use aitl_core::Status;
use serde::{Deserialize, Serialize};

/// The bundled sounds; `None` (the default) plays nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SoundName {
    #[default]
    None,
    Pulse,
    Knock,
    Bell,
    Chime,
    Ping,
}

/// One alert's settings ("Needs you" or "Done").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cue {
    pub sound: SoundName,
    /// Percent, 0–100.
    pub volume: u8,
    pub muted: bool,
}

impl Default for Cue {
    fn default() -> Self {
        Cue { sound: SoundName::None, volume: 70, muted: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SoundSettings {
    pub blocked: Cue,
    pub done: Cue,
}

/// What to play for an alert about `status`: the sound and its gain (0.0–1.0), or nothing.
#[allow(dead_code)] // wired to the player in the next commit
pub fn to_play(s: &SoundSettings, status: Status) -> Option<(SoundName, f32)> {
    let cue = match status {
        Status::Blocked => s.blocked,
        Status::Done => s.done,
        Status::Working => return None,
    };
    let gain = f32::from(cue.volume.min(100)) / 100.0;
    (cue.sound != SoundName::None && !cue.muted && gain > 0.0).then_some((cue.sound, gain))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(blocked: Cue) -> SoundSettings {
        SoundSettings { blocked, done: Cue::default() }
    }

    #[test]
    fn none_muted_or_zero_plays_nothing() {
        let on = Cue { sound: SoundName::Pulse, volume: 70, muted: false };
        assert_eq!(to_play(&with(on), Status::Blocked), Some((SoundName::Pulse, 0.7)));
        assert_eq!(to_play(&with(Cue { sound: SoundName::None, ..on }), Status::Blocked), None);
        assert_eq!(to_play(&with(Cue { muted: true, ..on }), Status::Blocked), None);
        assert_eq!(to_play(&with(Cue { volume: 0, ..on }), Status::Blocked), None);
        assert_eq!(to_play(&with(on), Status::Working), None, "working never sounds");
        assert_eq!(to_play(&with(on), Status::Done), None, "done uses its own settings (None by default)");
    }

    #[test]
    fn volume_maps_to_gain() {
        let s = SoundSettings { blocked: Cue::default(), done: Cue { sound: SoundName::Chime, volume: 100, muted: false } };
        assert_eq!(to_play(&s, Status::Done), Some((SoundName::Chime, 1.0)));
        let s = SoundSettings { done: Cue { volume: 255, ..s.done }, ..s };
        assert_eq!(to_play(&s, Status::Done), Some((SoundName::Chime, 1.0)), "clamped");
    }
}
