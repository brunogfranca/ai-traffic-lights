//! Sound alerts: which sound plays for an alert, and the player that plays it.

use aitl_core::Status;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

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
    // The owner's own recordings (MP3, bundled as-is).
    Blocked,
    Ding,
    SoftChime,
}

/// Every sound that has audio, in menu order (after None). Used by the tests and
/// `examples/sound_check.rs`; the menu itself is in `settings-view.js`.
#[allow(dead_code)]
pub const ALL: [SoundName; 8] = [
    SoundName::Pulse,
    SoundName::Knock,
    SoundName::Bell,
    SoundName::Chime,
    SoundName::Ping,
    SoundName::Blocked,
    SoundName::Ding,
    SoundName::SoftChime,
];

/// Reads a sound name; one this version doesn't know (from a newer version) reads as
/// `None`, so it can't make the whole settings file unreadable.
fn lenient_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<SoundName, D::Error> {
    let name = String::deserialize(d)?;
    Ok(serde_json::from_value(serde_json::Value::String(name)).unwrap_or_default())
}

/// One alert's settings ("Needs you" or "Done").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cue {
    #[serde(deserialize_with = "lenient_name")]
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
        SoundName::Blocked => Some(include_bytes!("../sounds/blocked.mp3")),
        SoundName::Ding => Some(include_bytes!("../sounds/ding.mp3")),
        SoundName::SoftChime => Some(include_bytes!("../sounds/soft-chime.mp3")),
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

/// Close the audio device after this much quiet: an open output stream can keep a
/// laptop from sleeping and drains battery.
pub const IDLE_CLOSE: Duration = Duration::from_secs(4);
/// Longer than any bundled sound (all under 2 s; a test checks): a device still "busy" after this has stalled
/// (unplugged mid-sound), so it's reopened instead of dropping every later alert.
pub const LONGEST_SOUND: Duration = Duration::from_millis(2500);

/// The player loop: one sound at a time. Returns how many requests it dropped.
pub fn run(rx: Receiver<Request>, open: impl Fn() -> Result<Box<dyn Output>, String>) -> usize {
    run_with(rx, open, IDLE_CLOSE, LONGEST_SOUND)
}

/// `run` with the time limits as parameters (tests use short ones).
pub fn run_with(rx: Receiver<Request>, open: impl Fn() -> Result<Box<dyn Output>, String>, idle: Duration, longest: Duration) -> usize {
    let mut out: Option<Box<dyn Output>> = None;
    // When the current device last started a sound (None: nothing played on it yet), and
    // when it was last opened or used.
    let mut started: Option<Instant> = None;
    let mut last_used = Instant::now();
    let mut dropped = 0;
    loop {
        let req = if out.is_some() {
            match rx.recv_timeout(idle.min(Duration::from_millis(250))) {
                Ok(r) => r,
                Err(RecvTimeoutError::Timeout) => {
                    let playing = started.is_some_and(|t| t.elapsed() < longest) && out.as_ref().is_some_and(|o| o.busy());
                    if !playing && last_used.elapsed() >= idle {
                        out = None; // quiet: release the device
                        started = None;
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(r) => r,
                Err(_) => break,
            }
        };
        let Some(audio) = bytes(req.sound) else {
            dropped += 1;
            continue;
        };
        // Still "busy" long after any sound would have ended: the stream stalled. Reopen.
        if out.as_ref().is_some_and(|o| o.busy()) && started.is_some_and(|t| t.elapsed() >= longest) {
            eprintln!("sound: output stalled; reopening");
            out = None;
            started = None;
        }
        if out.is_none() {
            match open() {
                Ok(o) => {
                    out = Some(o);
                    last_used = Instant::now();
                }
                Err(e) => eprintln!("sound: no audio output: {e}"),
            }
        }
        let Some(o) = out.as_mut() else {
            dropped += 1;
            continue;
        };
        if started.is_some() && o.busy() && !req.interrupt {
            dropped += 1; // one sound at a time: a burst of alerts isn't a burst of noise
            continue;
        }
        match o.play(audio, req.gain) {
            Ok(()) => {
                started = Some(Instant::now());
                last_used = Instant::now();
            }
            Err(e) => {
                eprintln!("sound: {e}");
                out = None;
                started = None;
                dropped += 1;
            }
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
    use std::time::Duration;

    #[test]
    fn every_sound_name_has_audio() {
        assert_eq!(bytes(SoundName::None), None);
        for name in ALL {
            let b = bytes(name).unwrap_or_else(|| panic!("{name:?} has no audio"));
            let d = rodio::Decoder::new(std::io::Cursor::new(b)).expect("decodes");
            let len = rodio::Source::total_duration(&d).expect("known length");
            assert!(len > Duration::ZERO && len < Duration::from_secs(2), "{name:?}: {len:?}");
            assert!(len < LONGEST_SOUND, "{name:?} must end before the stall check");
        }
        assert_eq!(ALL.len(), 8, "the five synthesised sounds and the owner's three");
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

    /// Counts opens; plays always succeed; `busy` is fixed by the test.
    fn counting(opens: Arc<Mutex<usize>>, busy: bool, played: Arc<Mutex<Vec<f32>>>) -> impl Fn() -> Result<Box<dyn Output>, String> {
        move || {
            *opens.lock().unwrap() += 1;
            let st = Arc::new(Mutex::new((busy, Vec::new())));
            Ok(Box::new(Recorder(st, played.clone())) as Box<dyn Output>)
        }
    }
    struct Recorder(Arc<Mutex<(bool, Vec<f32>)>>, Arc<Mutex<Vec<f32>>>);
    impl Output for Recorder {
        fn busy(&self) -> bool {
            self.0.lock().unwrap().0
        }
        fn play(&mut self, _b: &'static [u8], gain: f32) -> Result<(), String> {
            self.1.lock().unwrap().push(gain);
            Ok(())
        }
    }

    fn alert(gain: f32) -> Request {
        Request { sound: SoundName::Ping, gain, interrupt: false }
    }

    #[test]
    fn device_closes_when_idle_and_reopens() {
        // An open output stream can keep a laptop from sleeping: close it after a quiet spell.
        let (opens, played) = (Arc::new(Mutex::new(0)), Arc::new(Mutex::new(Vec::new())));
        let (tx, rx) = mpsc::channel();
        let open = counting(opens.clone(), false, played.clone());
        let h = std::thread::spawn(move || run_with(rx, open, Duration::from_millis(60), Duration::from_secs(5)));
        tx.send(alert(0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        tx.send(alert(0.2)).unwrap();
        drop(tx);
        h.join().unwrap();
        assert_eq!(*played.lock().unwrap(), vec![0.1, 0.2]);
        assert_eq!(*opens.lock().unwrap(), 2, "closed while idle, opened again for the second sound");
    }

    #[test]
    fn stalled_stream_is_reopened() {
        // A device lost mid-sound leaves the player "busy" forever: past the longest sound, reopen.
        let (opens, played) = (Arc::new(Mutex::new(0)), Arc::new(Mutex::new(Vec::new())));
        let (tx, rx) = mpsc::channel();
        let open = counting(opens.clone(), true, played.clone());
        let h = std::thread::spawn(move || run_with(rx, open, Duration::from_secs(5), Duration::from_millis(50)));
        tx.send(alert(0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        tx.send(alert(0.2)).unwrap();
        drop(tx);
        h.join().unwrap();
        assert_eq!(*played.lock().unwrap(), vec![0.1, 0.2], "the second alert isn't lost to a dead stream");
        assert_eq!(*opens.lock().unwrap(), 2);
    }

    #[test]
    fn unknown_sound_name_reads_as_none() {
        // A newer version's sound must not make the whole settings file unreadable.
        let c: Cue = serde_json::from_str(r#"{"sound":"Trumpet","volume":50,"muted":false}"#).unwrap();
        assert_eq!(c.sound, SoundName::None);
    }

    #[test]
    fn busy_player_drops_alerts_but_preview_interrupts() {
        let state = Arc::new(Mutex::new((true, Vec::new()))); // once a sound starts, it's still playing
        let (tx, rx) = mpsc::channel();
        tx.send(Request { sound: SoundName::Chime, gain: 0.1, interrupt: false }).unwrap(); // plays
        tx.send(Request { sound: SoundName::Chime, gain: 0.3, interrupt: false }).unwrap(); // dropped: busy
        tx.send(Request { sound: SoundName::Chime, gain: 0.9, interrupt: true }).unwrap(); // preview interrupts
        tx.send(Request { sound: SoundName::None, gain: 0.9, interrupt: true }).unwrap(); // nothing to play
        drop(tx);
        let s2 = state.clone();
        let dropped = run(rx, move || Ok(Box::new(Fake(s2.clone())) as Box<dyn Output>));
        assert_eq!(state.lock().unwrap().1, vec![0.1, 0.9], "the first alert, then the preview");
        assert_eq!(dropped, 2, "the alert while busy, and None");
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
