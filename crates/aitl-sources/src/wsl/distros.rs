//! Which WSL distros are running. Never starts one.

/// Names from `wsl.exe -l --running --quiet` output (UTF-8 via `WSL_UTF8=1`).
/// Drops blank lines, a leading BOM, and Docker Desktop's internal distros.
pub fn parse_running(stdout: &str) -> Vec<String> {
    stdout
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}').to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .collect()
}

/// Currently running distros. Listing never boots a distro.
#[cfg(windows)]
pub fn list_running() -> std::io::Result<Vec<String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut c = std::process::Command::new("wsl.exe");
    c.args(["-l", "--running", "--quiet"]).env("WSL_UTF8", "1").creation_flags(CREATE_NO_WINDOW);
    let out = super::cmd::output_within(&mut c, super::cmd::WSL_LIMIT)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "wsl.exe did not answer"))?;
    Ok(parse_running(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_running_filters_docker_and_blank_lines() {
        assert_eq!(parse_running("\u{feff}Ubuntu\r\ndocker-desktop\r\ndocker-desktop-data\r\n\r\n"), vec!["Ubuntu"]);
    }

    #[test]
    fn parse_running_keeps_names_with_spaces_and_unicode() {
        assert_eq!(parse_running("My Distro ü\n"), vec!["My Distro ü"]);
    }
}
