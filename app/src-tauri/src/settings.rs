//! The user's settings: a versioned JSON file in the app's config folder.

use aitl_core::{Config, LightConfig};
use aitl_sources::hub::{Machines, SourcesConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const VERSION: u32 = 1;

/// What a left click on the tray icon does (right click always opens the menu).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftClick {
    ShowSessions,
    DismissAll,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SourceSettings {
    /// The Herdr desktop app (herdr-core).
    pub herdr_app: bool,
    pub herdr_app_machines: Machines,
    /// The `herdr` command-line workspace.
    pub herdr_cli: bool,
    /// WSL distros to watch (Windows).
    pub wsl_distros: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Settings {
    pub version: u32,
    pub left_click: LeftClick,
    pub start_at_login: bool,
    pub auto_update: bool,
    pub sources: SourceSettings,
    pub light: LightConfig,
    pub wizard_done: bool,
    /// Hook locations the person installed ("native", "wsl:<distro>"): if they go
    /// missing, the app offers to put them back.
    #[serde(default)]
    pub hooks_wanted: Vec<String>,
    /// Sound alerts (Settings → Light); off (`None`) by default.
    #[serde(default)]
    pub sound: crate::sound::SoundSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOutcome {
    /// No file yet: first run.
    Missing,
    Loaded,
    /// The file couldn't be read; it was renamed to `.broken` and defaults are used.
    Recovered,
}

/// Defaults, with sources taken from what was detected on this machine.
pub fn defaults_from(detected: &SourcesConfig) -> Settings {
    Settings {
        version: VERSION,
        left_click: LeftClick::ShowSessions,
        start_at_login: true,
        auto_update: true,
        sources: SourceSettings {
            herdr_app: detected.herdr_app_enabled,
            herdr_app_machines: detected.herdr_app_machines,
            herdr_cli: detected.herdr_enabled,
            wsl_distros: detected.wsl_distros.clone(),
        },
        light: LightConfig::default(),
        wizard_done: false,
        hooks_wanted: Vec::new(),
        sound: crate::sound::SoundSettings::default(),
    }
}

/// Copies every key of `over` onto `base`, recursing into objects. Keys this
/// version doesn't know are carried along and ignored when deserialising.
fn overlay(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(existing) => overlay(existing, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

/// Reads the settings; anything missing takes the defaults. Never fails.
pub fn load(path: &Path, detected: &SourcesConfig) -> (Settings, LoadOutcome) {
    let defaults = defaults_from(detected);
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return (defaults, LoadOutcome::Missing),
    };
    let parsed = serde_json::from_str::<Value>(&text).ok().and_then(|file| {
        let mut merged = serde_json::to_value(&defaults).ok()?;
        overlay(&mut merged, &file);
        serde_json::from_value::<Settings>(merged).ok()
    });
    match parsed {
        Some(s) => (s, LoadOutcome::Loaded),
        None => {
            let _ = std::fs::rename(path, path.with_extension("json.broken"));
            (defaults, LoadOutcome::Recovered)
        }
    }
}

/// Writes the settings atomically (temp file, then rename).
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s).map_err(std::io::Error::other)? + "\n")?;
    std::fs::rename(&tmp, path)
}

pub fn to_core(s: &Settings) -> Config {
    Config { herdr_enabled: s.sources.herdr_cli, herdr_app_enabled: s.sources.herdr_app, light: s.light.clone() }
}

pub fn to_sources(s: &Settings) -> SourcesConfig {
    SourcesConfig {
        herdr_enabled: s.sources.herdr_cli,
        herdr_app_enabled: s.sources.herdr_app,
        herdr_app_machines: s.sources.herdr_app_machines,
        wsl_distros: s.sources.wsl_distros.clone(),
        endpoint: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aitl_core::LightMode;
    use aitl_sources::hub::{Machines, SourcesConfig};
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aitl-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn detected() -> SourcesConfig {
        SourcesConfig { herdr_enabled: false, herdr_app_enabled: true, herdr_app_machines: Machines::All, wsl_distros: vec!["Ubuntu".into()], endpoint: None }
    }

    #[test]
    fn missing_file_gives_detected_defaults() {
        let (s, outcome) = load(&dir("missing").join("settings.json"), &detected());
        assert_eq!(outcome, LoadOutcome::Missing);
        assert!(s.sources.herdr_app && !s.sources.herdr_cli);
        assert_eq!(s.sources.wsl_distros, vec!["Ubuntu".to_string()]);
        assert_eq!((s.left_click, s.version, s.wizard_done), (LeftClick::ShowSessions, 1, false));
        assert_eq!(s.light, aitl_core::LightConfig::default());
    }

    #[test]
    fn round_trip_save_load() {
        let p = dir("round").join("settings.json");
        let mut s = defaults_from(&detected());
        s.left_click = LeftClick::DismissAll;
        s.light.done = LightMode::BlinkThenOff;
        s.wizard_done = true;
        save(&p, &s).unwrap();
        assert_eq!(load(&p, &detected()), (s, LoadOutcome::Loaded));
    }

    #[test]
    fn unknown_fields_are_ignored_and_missing_fields_default() {
        let p = dir("partial").join("settings.json");
        std::fs::write(&p, r#"{"version":1,"left_click":"DismissAll","light":{"max_pct":60},"from_the_future":{"x":1}}"#).unwrap();
        let (s, outcome) = load(&p, &detected());
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(s.left_click, LeftClick::DismissAll);
        assert_eq!(s.light.max_pct, 60);
        assert_eq!(s.light.dimmed_pct, 15, "missing nested field takes the default");
        assert!(s.sources.herdr_app, "missing section takes the detected default");
    }

    #[test]
    fn old_file_gets_sound_defaults() {
        // A settings file written by v0.3.0 has no "sound": sounds stay off.
        let p = dir("nosound").join("settings.json");
        std::fs::write(&p, r#"{"version":1,"left_click":"DismissAll","wizard_done":true}"#).unwrap();
        let (s, outcome) = load(&p, &detected());
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(s.sound, crate::sound::SoundSettings::default());
        assert_eq!(s.sound.done.sound, crate::sound::SoundName::None);
    }

    #[test]
    fn corrupt_file_is_renamed_and_defaults_used() {
        let d = dir("corrupt");
        let p = d.join("settings.json");
        std::fs::write(&p, r#"{"version":1,"left_cl"#).unwrap();
        let (s, outcome) = load(&p, &detected());
        assert_eq!(outcome, LoadOutcome::Recovered);
        assert_eq!(s, defaults_from(&detected()));
        assert!(d.join("settings.json.broken").exists());
    }

    #[test]
    fn save_is_atomic() {
        let d = dir("atomic");
        let p = d.join("settings.json");
        save(&p, &defaults_from(&detected())).unwrap();
        let names: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec!["settings.json".to_string()], "no temp file left");
        let _: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    }

    #[test]
    fn to_core_and_to_sources_map_fields() {
        let mut s = defaults_from(&detected());
        s.sources.herdr_cli = true;
        s.sources.herdr_app_machines = Machines::ThisComputer;
        s.light.max_pct = 70;
        let c = to_core(&s);
        assert!(c.herdr_enabled && c.herdr_app_enabled);
        assert_eq!(c.light.max_pct, 70);
        let src = to_sources(&s);
        assert_eq!((src.herdr_enabled, src.herdr_app_enabled, src.herdr_app_machines), (true, true, Machines::ThisComputer));
        assert_eq!(src.wsl_distros, vec!["Ubuntu".to_string()]);
    }
}
