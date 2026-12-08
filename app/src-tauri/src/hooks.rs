//! Claude Code hooks per location (this computer, each WSL distro): status,
//! install, repair, remove. Hooks call this app in hook mode.

use aitl_sources::installer::locations::Location;
use aitl_sources::installer::merge::{desired_hooks, HookStatus, MARKER};
use aitl_sources::installer::{apply, Action, InstallError};
use aitl_sources::wire::HookState;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum RowStatus {
    Installed,
    NotInstalled,
    NeedsRepair,
    /// A selected WSL distro that isn't running: shown, never touched.
    NotRunning,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookRow {
    /// "native" or "wsl:<distro>"
    pub id: String,
    pub label: String,
    pub status: RowStatus,
}

/// Finds a running distro's Claude settings (`None` if unreachable).
pub type WslLocator = Box<dyn Fn(&str, &[String]) -> Option<Location> + Send + Sync>;

/// Where hooks go and what they run. `wsl_location` is only ever called for
/// running distros.
pub struct HookEnv {
    pub native: Location,
    pub exe: PathBuf,
    pub wsl_location: WslLocator,
}

fn state_name(s: HookState) -> String {
    serde_json::to_value(s).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// `"<app>" hook <state> --aitl-v1`: forward slashes, quoted only if the path has spaces,
/// so it works whether Claude runs hooks with sh or PowerShell.
pub fn native_command(exe: &Path, s: HookState) -> String {
    let path = exe.display().to_string().replace('\\', "/");
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    format!("{path} hook {} {MARKER}", state_name(s))
}

fn wsl_command(s: HookState) -> String {
    format!("~/.config/aitl/hook {} {MARKER}", state_name(s))
}

fn native_label() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "This computer"
    }
}

fn status_of(r: Result<HookStatus, InstallError>) -> RowStatus {
    match r {
        Ok(HookStatus::Installed) => RowStatus::Installed,
        Ok(HookStatus::NotInstalled) => RowStatus::NotInstalled,
        Ok(HookStatus::NeedsRepair) => RowStatus::NeedsRepair,
        Err(InstallError::Unparsable(_)) => RowStatus::Error("settings.json isn't valid JSON; fix it first".into()),
        Err(InstallError::Io(e)) => RowStatus::Error(e.to_string()),
    }
}

fn desired_for(env: &HookEnv, native: bool) -> Value {
    if native {
        desired_hooks(|s| native_command(&env.exe, s))
    } else {
        desired_hooks(wsl_command)
    }
}

/// Runs `action` at one location (`Check` only reads).
pub fn act(env: &HookEnv, id: &str, action: Action, running: &[String]) -> HookRow {
    if id == "native" {
        let status = status_of(apply(&env.native, action, &desired_for(env, true)));
        return HookRow { id: id.into(), label: native_label().into(), status };
    }
    let distro = id.strip_prefix("wsl:").unwrap_or(id);
    let label = format!("WSL: {distro}");
    if !running.iter().any(|d| d == distro) {
        return HookRow { id: id.into(), label, status: RowStatus::NotRunning };
    }
    let status = match (env.wsl_location)(distro, running) {
        Some(loc) => status_of(apply(&loc, action, &desired_for(env, false))),
        None => RowStatus::Error("couldn't reach this distro's home folder".into()),
    };
    HookRow { id: id.into(), label, status }
}

/// The real environment: this computer's Claude settings, this app's binary.
pub fn real_env() -> HookEnv {
    HookEnv {
        native: aitl_sources::installer::locations::native(),
        exe: std::env::current_exe().unwrap_or_default(),
        wsl_location: Box::new(|d: &str, running: &[String]| aitl_sources::installer::locations::wsl(d, running)),
    }
}

/// Running WSL distros (empty outside Windows). Listing never boots WSL.
pub fn running_distros() -> Vec<String> {
    #[cfg(windows)]
    return aitl_sources::wsl::distros::list_running().unwrap_or_default();
    #[cfg(not(windows))]
    Vec::new()
}

/// Every installed WSL distro except Docker Desktop's (listing never boots WSL).
pub fn all_distros() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("wsl.exe");
        c.args(["-l", "--quiet"]).env("WSL_UTF8", "1").creation_flags(0x0800_0000);
        aitl_sources::wsl::cmd::output_within(&mut c, aitl_sources::wsl::cmd::WSL_LIMIT)
            .filter(|o| o.status.success())
            .map(|o| aitl_sources::wsl::distros::parse_running(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// "install" / "repair" / "remove" / "check".
pub fn parse_action(a: &str) -> Action {
    match a {
        "install" | "repair" => Action::Install,
        "remove" => Action::Remove,
        _ => Action::Check,
    }
}

/// One row per location: this computer, then each selected WSL distro.
pub fn rows(env: &HookEnv, selected_wsl: &[String], running: &[String]) -> Vec<HookRow> {
    let mut out = vec![act(env, "native", Action::Check, running)];
    out.extend(selected_wsl.iter().map(|d| act(env, &format!("wsl:{d}"), Action::Check, running)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aitl_sources::installer::locations::Location;
    use aitl_sources::installer::Action;
    use aitl_sources::wire::HookState;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn env(name: &str, probes: Arc<AtomicUsize>) -> HookEnv {
        let d = std::env::temp_dir().join(format!("aitl-hooks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        HookEnv {
            native: Location::Native(d.join(".claude/settings.json")),
            exe: PathBuf::from("C:/Program Files/AI Traffic Lights/aitl.exe"),
            wsl_location: Box::new(move |_d: &str, _r: &[String]| {
                probes.fetch_add(1, Ordering::SeqCst);
                None
            }),
        }
    }

    #[test]
    fn native_command_uses_app_binary_hook_mode() {
        assert_eq!(native_command(Path::new("C:\\Apps\\aitl\\aitl.exe"), HookState::Done), "C:/Apps/aitl/aitl.exe hook done --aitl-v1");
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(native_command(Path::new("/Applications/AI Traffic Lights.app/Contents/MacOS/aitl"), HookState::Working),
            "\"/Applications/AI Traffic Lights.app/Contents/MacOS/aitl\" hook working --aitl-v1");
    }

    #[test]
    fn rows_list_native_then_selected_wsl() {
        let e = env("rows", Arc::default());
        let r = rows(&e, &["Ubuntu".into()], &[]);
        assert_eq!(r.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["native", "wsl:Ubuntu"]);
        assert_eq!(r[0].status, RowStatus::NotInstalled);
        assert_eq!(r[1].label, "WSL: Ubuntu");
    }

    #[test]
    fn stopped_distro_is_not_running_and_untouched() {
        let probes = Arc::new(AtomicUsize::new(0));
        let e = env("stopped", probes.clone());
        assert_eq!(rows(&e, &["Ubuntu".into()], &[])[1].status, RowStatus::NotRunning);
        assert_eq!(act(&e, "wsl:Ubuntu", Action::Install, &[]).status, RowStatus::NotRunning);
        assert_eq!(probes.load(Ordering::SeqCst), 0, "a stopped distro is never probed (that would boot WSL)");
    }

    #[test]
    fn install_then_check_reports_installed() {
        let e = env("install", Arc::default());
        assert_eq!(act(&e, "native", Action::Install, &[]).status, RowStatus::Installed);
        assert_eq!(rows(&e, &[], &[])[0].status, RowStatus::Installed);
    }

    #[test]
    fn remove_reports_not_installed() {
        let e = env("remove", Arc::default());
        act(&e, "native", Action::Install, &[]);
        assert_eq!(act(&e, "native", Action::Remove, &[]).status, RowStatus::NotInstalled);
    }
}
