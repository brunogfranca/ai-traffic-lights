//! Applies a new `Settings` to the running app: saves it, then touches only
//! the parts that changed (core config, sources, tray left-click).

use crate::settings::{save, to_core, LeftClick, Settings};
use aitl_sources::hub::Machines;
use std::path::PathBuf;

/// The running pieces a settings change can affect.
pub trait Targets: Send {
    fn core(&mut self, c: aitl_core::Config);
    fn herdr(&mut self, on: bool);
    fn herdr_app(&mut self, on: bool, m: Machines);
    fn wsl(&mut self, distros: Vec<String>);
    fn left_click(&mut self, l: LeftClick);
    /// Start at login on or off (registers this exe, so it also follows a moved app).
    fn autostart(&mut self, on: bool);
    /// "Install updates automatically" on or off.
    fn auto_update(&mut self, on: bool);
    /// Sound alert settings changed.
    fn sound(&mut self, s: crate::sound::SoundSettings);
}

pub struct Controller<T: Targets> {
    current: Settings,
    targets: T,
    path: PathBuf,
}

impl<T: Targets> Controller<T> {
    pub fn new(current: Settings, targets: T, path: PathBuf) -> Self {
        Controller { current, targets, path }
    }

    /// At startup: make OS-level state match the settings (the exe may have moved).
    pub fn sync_platform(&mut self) {
        self.targets.autostart(self.current.start_at_login);
    }

    pub fn current(&self) -> &Settings {
        &self.current
    }

    /// Saves `new`, then applies only what changed.
    pub fn apply(&mut self, new: Settings) -> std::io::Result<()> {
        save(&self.path, &new)?;
        let (old, n) = (&self.current.sources, &new.sources);
        if new.light != self.current.light || n.herdr_cli != old.herdr_cli || n.herdr_app != old.herdr_app {
            self.targets.core(to_core(&new));
        }
        if n.herdr_cli != old.herdr_cli {
            self.targets.herdr(n.herdr_cli);
        }
        if n.herdr_app != old.herdr_app || n.herdr_app_machines != old.herdr_app_machines {
            self.targets.herdr_app(n.herdr_app, n.herdr_app_machines);
        }
        if n.wsl_distros != old.wsl_distros {
            self.targets.wsl(n.wsl_distros.clone());
        }
        if new.start_at_login != self.current.start_at_login {
            self.targets.autostart(new.start_at_login);
        }
        if new.auto_update != self.current.auto_update {
            self.targets.auto_update(new.auto_update);
        }
        if new.sound != self.current.sound {
            self.targets.sound(new.sound);
        }
        if new.left_click != self.current.left_click {
            self.targets.left_click(new.left_click);
        }
        self.current = new;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{defaults_from, load, LeftClick};
    use aitl_core::LightMode;
    use aitl_sources::hub::{Machines, SourcesConfig};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Calls(Vec<String>);

    struct Fake(Arc<Mutex<Calls>>, PathBuf);
    impl Targets for Fake {
        fn core(&mut self, c: aitl_core::Config) {
            let saved = load(&self.1, &detected()).0;
            self.0.lock().unwrap().0.push(format!("core max={} saved_max={}", c.light.max_pct, saved.light.max_pct));
        }
        fn herdr(&mut self, on: bool) { self.0.lock().unwrap().0.push(format!("herdr {on}")); }
        fn herdr_app(&mut self, on: bool, m: Machines) { self.0.lock().unwrap().0.push(format!("herdr_app {on} {m:?}")); }
        fn wsl(&mut self, d: Vec<String>) { self.0.lock().unwrap().0.push(format!("wsl {d:?}")); }
        fn left_click(&mut self, l: LeftClick) { self.0.lock().unwrap().0.push(format!("left {l:?}")); }
        fn autostart(&mut self, on: bool) { self.0.lock().unwrap().0.push(format!("autostart {on}")); }
        fn auto_update(&mut self, on: bool) { self.0.lock().unwrap().0.push(format!("auto_update {on}")); }
        fn sound(&mut self, s: crate::sound::SoundSettings) { self.0.lock().unwrap().0.push(format!("sound {:?} {}", s.done.sound, s.done.volume)); }
    }

    fn detected() -> SourcesConfig {
        SourcesConfig { herdr_enabled: false, herdr_app_enabled: true, herdr_app_machines: Machines::All, wsl_distros: vec![], endpoint: None }
    }

    fn rig(name: &str) -> (Controller<Fake>, Arc<Mutex<Calls>>) {
        let d = std::env::temp_dir().join(format!("aitl-ctrl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let path = d.join("settings.json");
        let calls = Arc::new(Mutex::new(Calls::default()));
        (Controller::new(defaults_from(&detected()), Fake(calls.clone(), path.clone()), path), calls)
    }

    fn calls(c: &Arc<Mutex<Calls>>) -> Vec<String> {
        std::mem::take(&mut c.lock().unwrap().0)
    }

    #[test]
    fn start_at_login_change_reaches_autostart() {
        let (mut ctl, c) = rig("autostart");
        let mut s = ctl.current().clone();
        s.start_at_login = false;
        ctl.apply(s.clone()).unwrap();
        assert_eq!(calls(&c), vec!["autostart false"]);
        s.light.max_pct = 50;
        ctl.apply(s).unwrap();
        assert!(!calls(&c).iter().any(|x| x.starts_with("autostart")), "unrelated change leaves autostart alone");
    }

    #[test]
    fn sound_change_reaches_target() {
        let (mut ctl, c) = rig("sound");
        let mut s = ctl.current().clone();
        s.sound.done.sound = crate::sound::SoundName::Chime;
        s.sound.done.volume = 40;
        ctl.apply(s.clone()).unwrap();
        assert_eq!(calls(&c), vec!["sound Chime 40"]);
        ctl.apply(s).unwrap();
        assert!(calls(&c).is_empty(), "unchanged sound: no call");
    }

    #[test]
    fn auto_update_change_reaches_target() {
        let (mut ctl, c) = rig("autoupd");
        let mut s = ctl.current().clone();
        s.auto_update = false;
        ctl.apply(s).unwrap();
        assert_eq!(calls(&c), vec!["auto_update false"]);
    }

    #[test]
    fn startup_sync_reapplies_autostart() {
        let (mut ctl, c) = rig("sync");
        ctl.sync_platform();
        assert_eq!(calls(&c), vec!["autostart true"]);
    }

    #[test]
    fn apply_calls_only_changed_targets() {
        let (mut ctl, c) = rig("only");
        let mut s = ctl.current().clone();
        s.left_click = LeftClick::DismissAll;
        ctl.apply(s).unwrap();
        assert_eq!(calls(&c), vec!["left DismissAll"]);
    }

    #[test]
    fn toggling_a_source_twice_ends_in_requested_state() {
        let (mut ctl, c) = rig("toggle");
        let mut s = ctl.current().clone();
        s.sources.herdr_app = false;
        ctl.apply(s.clone()).unwrap();
        s.sources.herdr_app = true;
        ctl.apply(s).unwrap();
        let got: Vec<String> = calls(&c).into_iter().filter(|x| x.starts_with("herdr_app")).collect();
        assert_eq!(got, vec!["herdr_app false All", "herdr_app true All"]);
        assert!(ctl.current().sources.herdr_app);
    }

    #[test]
    fn light_change_reaches_core_config() {
        let (mut ctl, c) = rig("light");
        let mut s = ctl.current().clone();
        s.light.max_pct = 60;
        s.light.done = LightMode::BlinkThenOff;
        ctl.apply(s).unwrap();
        assert_eq!(calls(&c), vec!["core max=60 saved_max=60"]);
    }

    #[test]
    fn apply_saves_before_applying() {
        let (mut ctl, c) = rig("saves");
        let mut s = ctl.current().clone();
        s.light.max_pct = 42;
        ctl.apply(s).unwrap();
        assert_eq!(calls(&c), vec!["core max=42 saved_max=42"], "file already had the new value when the core was told");
    }

    #[test]
    fn machines_change_reaches_sources() {
        let (mut ctl, c) = rig("machines");
        let mut s = ctl.current().clone();
        s.sources.herdr_app_machines = Machines::ThisComputer;
        ctl.apply(s).unwrap();
        assert_eq!(calls(&c), vec!["herdr_app true ThisComputer"]);
    }
}
