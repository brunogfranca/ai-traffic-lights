//! What the setup wizard needs to know about this machine.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WslInfo {
    pub name: String,
    pub running: bool,
    /// Whether python3 is installed; `None` if not checked (stopped distros are never touched).
    pub python3: Option<bool>,
    /// Whether the Herdr CLI socket exists in it; `None` if not checked.
    pub herdr: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Environment {
    /// "windows", "macos" or "linux"
    pub os: &'static str,
    pub herdr_app: bool,
    pub herdr_cli: bool,
    /// Where the Herdr CLI was found when it isn't on this computer itself ("WSL: Ubuntu").
    pub herdr_cli_where: Option<String>,
    pub wsl: Vec<WslInfo>,
}

/// One entry per installed distro; the probes (python3, Herdr socket) run only for running ones.
pub fn wsl_info(all: &[String], running: &[String], python3: impl Fn(&str) -> bool, herdr: impl Fn(&str) -> bool) -> Vec<WslInfo> {
    all.iter()
        .map(|name| {
            let is_running = running.contains(name);
            WslInfo {
                name: name.clone(),
                running: is_running,
                python3: is_running.then(|| python3(name)),
                herdr: is_running.then(|| herdr(name)),
            }
        })
        .collect()
}

/// (Herdr CLI found anywhere, where if not on this computer).
pub fn herdr_cli(native: bool, wsl: &[WslInfo]) -> (bool, Option<String>) {
    if native {
        return (true, None);
    }
    match wsl.iter().find(|d| d.herdr == Some(true)) {
        Some(d) => (true, Some(format!("WSL: {}", d.name))),
        None => (false, None),
    }
}

/// `test -S ~/.config/herdr/herdr.sock` inside a running distro. Starts in the
/// distro's home (`--cd ~`) so no shell or quoting is involved.
#[cfg(windows)]
fn herdr_in(distro: &str) -> bool {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("wsl.exe");
    c.args(["-d", distro, "--cd", "~", "-e", "test", "-S", ".config/herdr/herdr.sock"]).creation_flags(0x0800_0000);
    aitl_sources::wsl::cmd::output_within(&mut c, aitl_sources::wsl::cmd::WSL_LIMIT).is_some_and(|o| o.status.success())
}

#[cfg(not(windows))]
fn herdr_in(_distro: &str) -> bool {
    false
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
    let wsl = wsl_info(&crate::hooks::all_distros(), &crate::hooks::running_distros(), python3_in, herdr_in);
    let (herdr_cli, herdr_cli_where) = herdr_cli(found.herdr_enabled, &wsl);
    Environment { os, herdr_app: found.herdr_app_enabled, herdr_cli, herdr_cli_where, wsl }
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
        }, |_: &str| false);
        assert_eq!(*probed.lock().unwrap(), vec!["Ubuntu".to_string()], "only running distros are probed");
        assert_eq!(info[0], WslInfo { name: "Ubuntu".into(), running: true, python3: Some(true), herdr: Some(false) });
        assert_eq!(info[1], WslInfo { name: "Debian".into(), running: false, python3: None, herdr: None });
    }

    #[test]
    fn herdr_probe_only_for_running_distros() {
        let probed = Arc::new(Mutex::new(Vec::new()));
        let p = probed.clone();
        let info = wsl_info(&["Ubuntu".into(), "Old".into()], &["Ubuntu".into()], |_: &str| true, move |d: &str| {
            p.lock().unwrap().push(d.to_string());
            false
        });
        assert_eq!(*probed.lock().unwrap(), vec!["Ubuntu".to_string()]);
        assert_eq!(info[1].herdr, None);
    }

    #[test]
    fn herdr_cli_found_in_any_running_distro() {
        let wsl = wsl_info(&["Ubuntu".into(), "Debian".into()], &["Ubuntu".into(), "Debian".into()], |_: &str| true, |d: &str| d == "Debian");
        assert_eq!(herdr_cli(false, &wsl), (true, Some("WSL: Debian".into())));
        assert_eq!(herdr_cli(true, &wsl), (true, None), "found on this computer first");
        assert_eq!(herdr_cli(false, &wsl[..1]), (false, None));
    }
}
