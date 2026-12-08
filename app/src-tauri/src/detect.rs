//! What the setup wizard needs to know about this machine.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WslInfo {
    pub name: String,
    pub running: bool,
    /// Whether python3 is installed; `None` if not checked (stopped distros are never touched).
    pub python3: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Environment {
    /// "windows", "macos" or "linux"
    pub os: &'static str,
    pub herdr_app: bool,
    pub herdr_cli: bool,
    pub wsl: Vec<WslInfo>,
}

/// One entry per installed distro; `probe` (python3 check) runs only for running ones.
pub fn wsl_info(all: &[String], running: &[String], probe: impl Fn(&str) -> bool) -> Vec<WslInfo> {
    all.iter()
        .map(|name| {
            let is_running = running.contains(name);
            WslInfo { name: name.clone(), running: is_running, python3: is_running.then(|| probe(name)) }
        })
        .collect()
}

/// `wsl.exe -d <distro> -e python3 --version` (only ever called for a running distro).
#[cfg(windows)]
fn python3_in(distro: &str) -> bool {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("wsl.exe");
    c.args(["-d", distro, "-e", "python3", "--version"]).creation_flags(0x0800_0000);
    aitl_sources::wsl::cmd::output_within(&mut c, aitl_sources::wsl::cmd::WSL_LIMIT).is_some_and(|o| o.status.success())
}

#[cfg(not(windows))]
fn python3_in(_distro: &str) -> bool {
    false
}

pub fn environment() -> Environment {
    let found = crate::defaults::detect();
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let wsl = wsl_info(&crate::hooks::all_distros(), &crate::hooks::running_distros(), python3_in);
    Environment { os, herdr_app: found.herdr_app_enabled, herdr_cli: found.herdr_enabled, wsl }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn detect_never_probes_stopped_distros() {
        let probed = Arc::new(Mutex::new(Vec::new()));
        let p = probed.clone();
        let info = wsl_info(&["Ubuntu".into(), "Debian".into()], &["Ubuntu".into()], move |d: &str| {
            p.lock().unwrap().push(d.to_string());
            true
        });
        assert_eq!(*probed.lock().unwrap(), vec!["Ubuntu".to_string()], "only running distros are probed");
        assert_eq!(info[0], WslInfo { name: "Ubuntu".into(), running: true, python3: Some(true) });
        assert_eq!(info[1], WslInfo { name: "Debian".into(), running: false, python3: None });
    }
}
