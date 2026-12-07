//! Which sources to run until the setup wizard (Plan 4b) lets the user choose.

use aitl_sources::hub::{Machines, SourcesConfig};

/// Detected sources on, all Herdr machines, every running WSL distro except Docker's.
pub fn detect_sources(herdr_socket_exists: bool, herdr_app_reachable: bool, running_distros: &[String]) -> SourcesConfig {
    SourcesConfig {
        herdr_enabled: herdr_socket_exists,
        herdr_app_enabled: herdr_app_reachable,
        herdr_app_machines: Machines::All,
        wsl_distros: running_distros.iter().filter(|d| !d.starts_with("docker-desktop")).cloned().collect(),
        endpoint: None,
    }
}

/// Looks at this machine: Herdr CLI socket, Herdr app core, running WSL distros.
pub fn detect() -> SourcesConfig {
    #[cfg(unix)]
    let herdr = aitl_sources::herdr::unix::socket_path().exists();
    #[cfg(not(unix))]
    let herdr = false; // on Windows the Herdr CLI lives in WSL (reached through the relay)
    let app = {
        use aitl_sources::herdr_app::transport::{socket_path, transport_for};
        transport_for(&socket_path()).open().is_ok()
    };
    #[cfg(windows)]
    let distros = aitl_sources::wsl::distros::list_running().unwrap_or_default();
    #[cfg(not(windows))]
    let distros: Vec<String> = Vec::new();
    detect_sources(herdr, app, &distros)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aitl_sources::hub::Machines;

    fn d(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn defaults_enable_detected_sources() {
        let c = detect_sources(true, true, &d(&["Ubuntu"]));
        assert!(c.herdr_enabled && c.herdr_app_enabled);
        assert_eq!(c.herdr_app_machines, Machines::All);
        assert_eq!(c.wsl_distros, d(&["Ubuntu"]));
        assert!(c.endpoint.is_none());
    }

    #[test]
    fn defaults_skip_docker_distros() {
        let c = detect_sources(false, false, &d(&["Ubuntu", "docker-desktop", "docker-desktop-data"]));
        assert_eq!(c.wsl_distros, d(&["Ubuntu"]));
    }

    #[test]
    fn nothing_detected_gives_hooks_only() {
        let c = detect_sources(false, false, &[]);
        assert!(!c.herdr_enabled && !c.herdr_app_enabled && c.wsl_distros.is_empty());
    }
}
