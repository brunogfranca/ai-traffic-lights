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
pub fn to_play(s: &SoundSettings, status: Status) -> Option<(SoundName, f32)> {
    let cue = match status {
        Status::Blocked => s.blocked,
        Status::Done => s.done,
        Status::Working => return None,
    };
    let gain = f32::from(cue.volume.min(100)) / 100.0;
    (cue.sound != SoundName::None && !cue.muted && gain > 0.0).then_some((cue.sound, gain))
}

/// The bundled audio for a sound (`None` has none).
pub fn bytes(name: SoundName) -> Option<&'static [u8]> {
    match name {
        SoundName::None => None,
        SoundName::Pulse => Some(include_bytes!("../sounds/pulse.wav")),
        SoundName::Knock => Some(include_bytes!("../sounds/knock.wav")),
        SoundName::Bell => Some(include_bytes!("../sounds/bell.wav")),
        SoundName::Chime => Some(include_bytes!("../sounds/chime.wav")),
        SoundName::Ping => Some(include_bytes!("../sounds/ping.wav")),
    }
}

/// What the player is asked to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub sound: SoundName,
    pub gain: f32,
    /// A preview interrupts whatever is playing; an alert is dropped while one plays.
    pub interrupt: bool,
}

/// The audio device, behind a trait so the player's rules can be tested without one.
pub trait Output {
    /// Still playing the last sound?
    fn busy(&self) -> bool;
    /// Plays `bytes` at `gain`, replacing any sound still playing.
    fn play(&mut self, bytes: &'static [u8], gain: f32) -> Result<(), String>;
}

/// The player loop: one sound at a time. Returns how many requests it dropped.
pub fn run(rx: std::sync::mpsc::Receiver<Request>, open: impl Fn() -> Result<Box<dyn Output>, String>) -> usize {
    let mut out: Option<Box<dyn Output>> = None;
    let mut dropped = 0;
    for req in rx {
        let Some(audio) = bytes(req.sound) else {
            dropped += 1;
            continue;
        };
        // Opened on first use and again after a failure (device unplugged, none at all).
        if out.is_none() {
            match open() {
                Ok(o) => out = Some(o),
                Err(e) => eprintln!("sound: no audio output: {e}"),
            }
        }
        let Some(o) = out.as_mut() else {
            dropped += 1;
            continue;
        };
        if o.busy() && !req.interrupt {
            dropped += 1; // one sound at a time: a burst of alerts isn't a burst of noise
            continue;
        }
        if let Err(e) = o.play(audio, req.gain) {
            eprintln!("sound: {e}");
            out = None;
            dropped += 1;
        }
    }
    dropped
}

/// The real device: rodio's default output, one `Player` per sound.
struct Rodio {
    sink: rodio::MixerDeviceSink,
    current: Option<rodio::Player>,
}

impl Output for Rodio {
    fn busy(&self) -> bool {
        self.current.as_ref().is_some_and(|p| !p.empty())
    }
    fn play(&mut self, bytes: &'static [u8], gain: f32) -> Result<(), String> {
        let source = rodio::Decoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let player = rodio::Player::connect_new(self.sink.mixer());
        player.set_volume(gain);
        player.append(source);
        self.current = Some(player); // dropping the previous one stops it
        Ok(())
    }
}

fn open_rodio() -> Result<Box<dyn Output>, String> {
    let mut sink = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
    sink.log_on_drop(false);
    Ok(Box::new(Rodio { sink, current: None }))
}

/// Starts the player thread (it owns the audio device) and returns its queue.
pub fn spawn_player() -> std::sync::mpsc::Sender<Request> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || run(rx, open_rodio));
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    #[test]
    fn every_sound_name_has_audio() {
        assert_eq!(bytes(SoundName::None), None);
        for name in [SoundName::Pulse, SoundName::Knock, SoundName::Bell, SoundName::Chime, SoundName::Ping] {
            let b = bytes(name).unwrap_or_else(|| panic!("{name:?} has no audio"));
            let d = rodio::Decoder::new(std::io::Cursor::new(b)).expect("decodes");
            let len = rodio::Source::total_duration(&d).expect("known length");
            assert!(len > std::time::Duration::ZERO && len < std::time::Duration::from_secs(1), "{name:?}: {len:?}");
        }
    }

    #[test]
    fn player_survives_without_output() {
        let (tx, rx) = mpsc::channel();
        for _ in 0..3 {
            tx.send(Request { sound: SoundName::Ping, gain: 0.5, interrupt: false }).unwrap();
        }
        drop(tx);
        assert_eq!(run(rx, || Err("no audio device".into())), 3, "dropped, no panic");
    }

    /// Records what it was asked to play; `busy` is whatever the test says.
    struct Fake(Arc<Mutex<(bool, Vec<f32>)>>);
    impl Output for Fake {
        fn busy(&self) -> bool {
            self.0.lock().unwrap().0
        }
        fn play(&mut self, _b: &'static [u8], gain: f32) -> Result<(), String> {
            self.0.lock().unwrap().1.push(gain);
            Ok(())
        }
    }

    #[test]
    fn busy_player_drops_alerts_but_preview_interrupts() {
        let state = Arc::new(Mutex::new((true, Vec::new()))); // a sound is already playing
        let (tx, rx) = mpsc::channel();
        tx.send(Request { sound: SoundName::Chime, gain: 0.3, interrupt: false }).unwrap();
        tx.send(Request { sound: SoundName::Chime, gain: 0.9, interrupt: true }).unwrap();
        tx.send(Request { sound: SoundName::None, gain: 0.9, interrupt: true }).unwrap();
        drop(tx);
        let s2 = state.clone();
        let dropped = run(rx, move || Ok(Box::new(Fake(s2.clone())) as Box<dyn Output>));
        assert_eq!(state.lock().unwrap().1, vec![0.9], "only the preview played");
        assert_eq!(dropped, 2, "the alert while busy, and None (nothing to play)");
    }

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
