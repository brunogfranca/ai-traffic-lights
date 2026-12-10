//! Installs, repairs and removes our Claude Code hooks in settings.json.

pub mod locations;
pub mod merge;

use locations::Location;
use merge::HookStatus;
use serde_json::Value;
use std::path::Path;

/// The WSL hook script, written to `~/.config/aitl/hook` in each selected distro.
pub const WSL_HOOK_SH: &str = include_str!("wsl_hook.sh");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Remove,
    Check,
    /// Install only if what's there is an older set of our hooks (`merge::is_outdated`); else just check.
    Upgrade,
}

#[derive(Debug)]
pub enum InstallError {
    /// settings.json isn't valid JSON (or not an object). Nothing was changed.
    Unparsable(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for InstallError {
    fn from(e: std::io::Error) -> Self {
        InstallError::Io(e)
    }
}

/// Applies `action` to the settings.json at `loc`, then returns the resulting status.
/// Missing or empty file counts as `{}`. Backs up once to `settings.json.bak-aitl`
/// before the first change, and writes atomically (temp file + rename).
pub fn apply(loc: &Location, action: Action, desired: &Value) -> Result<HookStatus, InstallError> {
    let path = loc.settings_path();
    let original = match std::fs::read_to_string(&path) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let current: Value = match original.as_deref().map(str::trim) {
        None | Some("") => Value::Object(Default::default()),
        Some(text) => serde_json::from_str(text).map_err(|e| InstallError::Unparsable(e.to_string()))?,
    };
    if !current.is_object() {
        return Err(InstallError::Unparsable("settings.json is not a JSON object".into()));
    }
    let updated = match action {
        Action::Check => return Ok(merge::status(&current, desired)),
        Action::Upgrade if !merge::is_outdated(&current, desired) => return Ok(merge::status(&current, desired)),
        Action::Upgrade => merge::install(current.clone(), desired),
        Action::Install => merge::install(current.clone(), desired),
        Action::Remove => merge::remove(current.clone()),
    };
    if updated != current {
        if let Some(text) = &original {
            let bak = path.with_file_name("settings.json.bak-aitl");
            if !bak.exists() {
                std::fs::write(&bak, text)?;
            }
        }
        write_atomic(&path, &(serde_json::to_string_pretty(&updated).unwrap_or_default() + "\n"))?;
    }
    if let (Location::Wsl { distro, home_unc }, Action::Install | Action::Upgrade) = (loc, action) {
        install_wsl_script(distro, home_unc)?;
    }
    Ok(merge::status(&updated, desired))
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    // Follow a symlink (e.g. settings.json kept in a dotfiles repo) so the link survives.
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = resolved.as_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.aitl-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Writes `~/.config/aitl/hook` into the distro and makes it executable.
fn install_wsl_script(distro: &str, home_unc: &Path) -> std::io::Result<()> {
    let dir = home_unc.join(".config").join("aitl");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("hook"), WSL_HOOK_SH)?;
    chmod_in_distro(distro)
}

#[cfg(windows)]
fn chmod_in_distro(distro: &str) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("wsl.exe")
        .args(["-d", distro, "-e", "sh", "-c", "chmod 755 \"$HOME/.config/aitl/hook\""])
        .creation_flags(0x0800_0000)
        .status()
        .map(|_| ())
}

#[cfg(not(windows))]
fn chmod_in_distro(_distro: &str) -> std::io::Result<()> {
    Ok(())
}
