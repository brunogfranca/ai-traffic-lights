//! Where settings.json files live. A WSL location exists only for a running distro.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A settings.json path on this machine.
    Native(PathBuf),
    /// A running WSL distro, reached through `\\wsl.localhost\<distro>\<home>`.
    Wsl { distro: String, home_unc: PathBuf },
}

impl Location {
    pub fn settings_path(&self) -> PathBuf {
        match self {
            Location::Native(p) => p.clone(),
            Location::Wsl { home_unc, .. } => home_unc.join(".claude").join("settings.json"),
        }
    }
}

/// `~/.claude/settings.json` (macOS, Linux) or `%USERPROFILE%\.claude\settings.json` (Windows).
pub fn native() -> Location {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    Location::Native(PathBuf::from(home).join(".claude").join("settings.json"))
}

/// `None` unless `distro` is in `running`: touching a stopped distro would boot it.
pub fn wsl(distro: &str, running: &[String]) -> Option<Location> {
    if !running.iter().any(|d| d == distro) {
        return None;
    }
    wsl_home(distro).map(|home| {
        let mut unc = PathBuf::from(format!(r"\\wsl.localhost\{distro}"));
        unc.extend(home.split('/').filter(|p| !p.is_empty()));
        Location::Wsl { distro: distro.to_string(), home_unc: unc }
    })
}

#[cfg(windows)]
fn wsl_home(distro: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("wsl.exe");
    c.args(["-d", distro, "-e", "printenv", "HOME"]).creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let out = crate::wsl::cmd::output_within(&mut c, crate::wsl::cmd::WSL_LIMIT)?;
    let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && home.starts_with('/')).then_some(home)
}

#[cfg(not(windows))]
fn wsl_home(_distro: &str) -> Option<String> {
    None
}
