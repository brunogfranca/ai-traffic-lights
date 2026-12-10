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

/// Why hooks can't point at `exe` right now, if they can't. A macOS app opened
/// straight from Downloads or a DMG runs from a temporary "App Translocation"
/// path that disappears when it quits, so hooks pointing there would break.
pub fn install_blocker(exe: &Path) -> Option<&'static str> {
    exe.to_string_lossy()
        .contains("/AppTranslocation/")
        .then_some("Move Tally Light to Applications, then open it again.")
}

/// Runs `action` at one location (`Check` only reads).
pub fn act(env: &HookEnv, id: &str, action: Action, running: &[String]) -> HookRow {
    if id == "native" {
        if matches!(action, Action::Install | Action::Upgrade) {
            if let Some(why) = install_blocker(&env.exe) {
                return HookRow { id: id.into(), label: native_label().into(), status: RowStatus::Error(why.into()) };
            }
        }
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

/// Removes our hooks from this computer and from every `installed` distro that is
/// running (a stopped one is left alone: its hook script fails open). Used on uninstall.
pub fn remove_all(env: &HookEnv, running: &[String], installed: &[String]) -> Vec<HookRow> {
    let mut out = vec![act(env, "native", Action::Remove, running)];
    out.extend(installed.iter().filter(|d| running.contains(d)).map(|d| act(env, &format!("wsl:{d}"), Action::Remove, running)));
    out
}

/// True if the app should offer repair at start: a location needs repair, or hooks
/// the person installed (`wanted`) are gone (e.g. a manual Windows upgrade ran the
/// old uninstaller). Stopped distros don't count.
pub fn needs_attention(rows: &[HookRow], wanted: &[String]) -> bool {
    rows.iter().any(|r| r.status == RowStatus::NeedsRepair || (r.status == RowStatus::NotInstalled && wanted.contains(&r.id)))
}

/// `wanted` after an Install or Remove at `id` finished with `status`.
pub fn wanted_after(wanted: &[String], id: &str, action: &Action, status: &RowStatus) -> Vec<String> {
    let mut out: Vec<String> = wanted.iter().filter(|w| *w != id).cloned().collect();
    let keep = match (action, status) {
        (Action::Install, RowStatus::Installed) => true,
        (Action::Remove, RowStatus::NotInstalled) => false,
        _ => wanted.iter().any(|w| w == id), // failed or a check: unchanged
    };
    if keep {
        let at = wanted.iter().position(|w| w == id).unwrap_or(out.len());
        out.insert(at.min(out.len()), id.to_string());
    }
    out
}

/// Hooks already installed count as wanted (installs made before this was tracked).
pub fn seed_wanted(wanted: &[String], rows: &[HookRow]) -> Vec<String> {
    let mut out = wanted.to_vec();
    for r in rows.iter().filter(|r| r.status == RowStatus::Installed) {
        if !out.contains(&r.id) {
            out.push(r.id.clone());
        }
    }
    out
}

/// At start: brings an older set of our hooks up to date (an update added a hook)
/// where the person wants hooks, without asking. Any other repair is left for them,
/// and so is one this can't do (e.g. an app not yet in Applications): the row keeps
/// its NeedsRepair, so the repair prompt still opens.
pub fn upgrade_outdated(env: &HookEnv, rows: Vec<HookRow>, wanted: &[String], running: &[String]) -> Vec<HookRow> {
    rows.into_iter()
        .map(|r| {
            if r.status != RowStatus::NeedsRepair || !wanted.contains(&r.id) {
                return r;
            }
            let up = act(env, &r.id, Action::Upgrade, running);
            if matches!(up.status, RowStatus::Error(_)) { r } else { up }
        })
        .collect()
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
            exe: PathBuf::from("C:/Program Files/Tally Light/aitl.exe"),
            wsl_location: Box::new(move |_d: &str, _r: &[String]| {
                probes.fetch_add(1, Ordering::SeqCst);
                None
            }),
        }
    }

    /// Writes our hooks for `events` only (an older version's set) at `e`'s native location.
    fn install_older(e: &HookEnv, exe: &Path) {
        let mut old = desired_hooks(|s| native_command(exe, s));
        old.as_object_mut().unwrap().shift_remove("PermissionRequest");
        aitl_sources::installer::apply(&e.native, Action::Install, &old).unwrap();
    }

    #[test]
    fn outdated_hooks_are_upgraded_only_where_wanted() {
        let e = env("upgrade", Arc::default());
        install_older(&e, &e.exe);
        let r = rows(&e, &[], &[]);
        assert_eq!(r[0].status, RowStatus::NeedsRepair);
        let untouched = upgrade_outdated(&e, r.clone(), &[], &[]);
        assert_eq!(untouched[0].status, RowStatus::NeedsRepair, "not wanted: left for the person");
        let up = upgrade_outdated(&e, r, &["native".into()], &[]);
        assert_eq!(up[0].status, RowStatus::Installed);
        assert!(!needs_attention(&up, &["native".into()]));
    }

    #[test]
    fn an_upgrade_that_cant_run_keeps_the_repair_prompt() {
        let mut e = env("upgrade-translocated", Arc::default());
        install_older(&e, &e.exe.clone());
        e.exe = PathBuf::from("/private/var/folders/x/AppTranslocation/y/d/Tally Light.app/Contents/MacOS/aitl");
        let rows = vec![HookRow { id: "native".into(), label: "macOS".into(), status: RowStatus::NeedsRepair }];
        let up = upgrade_outdated(&e, rows, &["native".into()], &[]);
        assert_eq!(up[0].status, RowStatus::NeedsRepair);
        assert!(needs_attention(&up, &["native".into()]));
    }

    #[test]
    fn hooks_for_a_moved_app_still_need_the_person() {
        let e = env("upgrade-moved", Arc::default());
        install_older(&e, Path::new("/old/place/aitl"));
        let up = upgrade_outdated(&e, rows(&e, &[], &[]), &["native".into()], &[]);
        assert_eq!(up[0].status, RowStatus::NeedsRepair);
        assert!(needs_attention(&up, &["native".into()]));
    }

    #[test]
    fn native_command_uses_app_binary_hook_mode() {
        assert_eq!(native_command(Path::new("C:\\Apps\\aitl\\aitl.exe"), HookState::Done), "C:/Apps/aitl/aitl.exe hook done --aitl-v1");
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(native_command(Path::new("/Applications/Tally Light.app/Contents/MacOS/aitl"), HookState::Working),
            "\"/Applications/Tally Light.app/Contents/MacOS/aitl\" hook working --aitl-v1");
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

    const TRANSLOCATED: &str = "/private/var/folders/x/AppTranslocation/ABC/d/Tally Light.app/Contents/MacOS/aitl";

    #[test]
    fn install_refused_from_translocated_path() {
        let mut e = env("transloc", Arc::default());
        e.exe = PathBuf::from(TRANSLOCATED);
        let Location::Native(file) = &e.native else { unreachable!() };
        assert_eq!(act(&e, "native", Action::Install, &[]).status,
            RowStatus::Error("Move Tally Light to Applications, then open it again.".into()));
        assert!(!file.exists(), "settings file untouched");
    }

    #[test]
    fn remove_still_allowed_when_translocated() {
        let mut e = env("transloc-rm", Arc::default());
        act(&e, "native", Action::Install, &[]);
        e.exe = PathBuf::from(TRANSLOCATED);
        assert_eq!(act(&e, "native", Action::Remove, &[]).status, RowStatus::NotInstalled);
    }

    #[test]
    fn remove_all_skips_stopped_distros() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let mut e = env("rmall", Arc::default());
        let s2 = seen.clone();
        e.wsl_location = Box::new(move |d: &str, _r: &[String]| { s2.lock().unwrap().push(d.into()); None });
        let rows = remove_all(&e, &["Ubuntu".into()], &["Ubuntu".into(), "Old".into()]);
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["native", "wsl:Ubuntu"]);
        assert_eq!(*seen.lock().unwrap(), vec!["Ubuntu".to_string()], "the stopped distro is never touched");
    }

    fn row(id: &str, s: RowStatus) -> HookRow {
        HookRow { id: id.into(), label: id.into(), status: s }
    }

    #[test]
    fn needs_attention_only_for_needs_repair() {
        let r = |s: RowStatus| row("x", s);
        assert!(!needs_attention(&[r(RowStatus::NotInstalled), r(RowStatus::NotRunning), r(RowStatus::Installed)], &[]));
        assert!(needs_attention(&[r(RowStatus::Installed), r(RowStatus::NeedsRepair)], &[]));
    }

    #[test]
    fn needs_attention_when_a_wanted_hook_was_removed() {
        // e.g. a manual Windows upgrade ran the old uninstaller
        let rows = [row("native", RowStatus::NotInstalled), row("wsl:Ubuntu", RowStatus::Installed)];
        assert!(needs_attention(&rows, &["native".into()]));
        assert!(!needs_attention(&rows, &["wsl:Ubuntu".into()]));
        assert!(!needs_attention(&[row("wsl:Old", RowStatus::NotRunning)], &["wsl:Old".into()]), "stopped distros aren't nagged about");
    }

    #[test]
    fn wanted_follows_install_and_remove() {
        let w = wanted_after(&[], "native", &Action::Install, &RowStatus::Installed);
        assert_eq!(w, vec!["native".to_string()]);
        let w = wanted_after(&w, "native", &Action::Install, &RowStatus::Installed);
        assert_eq!(w, vec!["native".to_string()], "no duplicates");
        assert_eq!(wanted_after(&w, "native", &Action::Install, &RowStatus::Error("x".into())), w, "a failed install changes nothing");
        assert!(wanted_after(&w, "native", &Action::Remove, &RowStatus::NotInstalled).is_empty());
    }

    #[test]
    fn installed_rows_seed_wanted() {
        let rows = [row("native", RowStatus::Installed), row("wsl:Ubuntu", RowStatus::NotInstalled)];
        assert_eq!(seed_wanted(&[], &rows), vec!["native".to_string()]);
        assert_eq!(seed_wanted(&["wsl:Ubuntu".into()], &rows), vec!["wsl:Ubuntu".to_string(), "native".to_string()]);
    }

    #[test]
    fn remove_reports_not_installed() {
        let e = env("remove", Arc::default());
        act(&e, "native", Action::Install, &[]);
        assert_eq!(act(&e, "native", Action::Remove, &[]).status, RowStatus::NotInstalled);
    }
}
