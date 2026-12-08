//! `aitl hook <state> [--aitl-v1]`: run by Claude Code hooks.
//! Always exits 0 and prints nothing, so a missing or broken app never
//! affects the agent. `AITL_HOOK_ENDPOINT` overrides the endpoint (tests).

use aitl_sources::hook::{build_line, default_endpoint, send, Endpoint};
use aitl_sources::wire::{encode, HookState};
use std::io::Read;
use std::time::Duration;

/// `Some(exit code)` if `args` asked for hook mode, else `None` (start the app).
pub fn hook_mode(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some("hook") {
        return None;
    }
    // Any panic is swallowed: the agent must never see an error from us.
    let _ = std::panic::catch_unwind(|| run(args));
    Some(0)
}

fn run(args: &[String]) {
    let Some(state) = args.get(2).and_then(|s| s.parse::<HookState>().ok()) else { return };
    let endpoint = match std::env::var("AITL_HOOK_ENDPOINT").ok().filter(|e| !e.is_empty()) {
        Some(e) if e.contains('/') || e.contains('\\') => Endpoint::UnixPath(e.into()),
        Some(e) => Endpoint::WindowsPipe(e),
        None => default_endpoint(),
    };
    let mut stdin = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin);
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let line = build_line(state, &stdin, env("HERDR_PANE_ID"), env("HC_TERMINAL_ID"));
    send(&endpoint, &encode(&line), Duration::from_millis(300));
}

/// `aitl uninstall-hooks --aitl-v1` (run by the Windows uninstaller).
pub fn is_uninstall(args: &[String]) -> bool {
    args.get(1).map(String::as_str) == Some("uninstall-hooks")
}

/// `Some(0)` after removing our hooks everywhere reachable, if `args` asked for it.
/// Never fails visibly: an uninstaller must not get stuck on us.
pub fn admin_mode(args: &[String]) -> Option<i32> {
    if !is_uninstall(args) {
        return None;
    }
    let _ = std::panic::catch_unwind(|| {
        crate::hooks::remove_all(&crate::hooks::real_env(), &crate::hooks::running_distros(), &crate::hooks::all_distros())
    });
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_hooks_args_recognized() {
        assert!(is_uninstall(&["aitl".into(), "uninstall-hooks".into(), "--aitl-v1".into()]));
        assert!(!is_uninstall(&["aitl".into()]));
        assert!(!is_uninstall(&["aitl".into(), "hook".into(), "done".into()]));
    }

    #[test]
    fn non_hook_args_return_none() {
        assert_eq!(hook_mode(&["aitl".into()]), None);
        assert_eq!(hook_mode(&["aitl".into(), "--settings".into()]), None);
    }
}
