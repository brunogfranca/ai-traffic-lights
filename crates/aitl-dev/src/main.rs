//! aitl-dev install-hooks [--wsl <distro>] | remove-hooks [--wsl <distro>] | run [--herdr] [--wsl <distro>]...
//!
//! Development harness until the Tauri app exists (Plan 4). Build the whole
//! workspace first so `aitl-hook` sits next to this binary.

use aitl_core::{Config, Core, Effect, Headline, Message};
use aitl_sources::hub::{start, Machines, SourcesConfig};
use aitl_sources::installer::{apply, locations, merge, Action};
use aitl_sources::wire::HookState;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wsl: Vec<String> = args.windows(2).filter(|w| w[0] == "--wsl").map(|w| w[1].clone()).collect();
    match args.first().map(String::as_str) {
        Some("install-hooks") => hooks(Action::Install, &wsl, hook_binary(&args)),
        Some("remove-hooks") => hooks(Action::Remove, &wsl, hook_binary(&args)),
        Some("check-hooks") => hooks(Action::Check, &wsl, hook_binary(&args)),
        Some("run") => {
            let flag = |f: &str| args.iter().any(|a| a == f);
            let machines = if flag("--this-computer") { Machines::ThisComputer } else { Machines::All };
            run(flag("--herdr"), flag("--herdr-app"), machines, wsl)
        }
        _ => eprintln!("usage: aitl-dev install-hooks|remove-hooks|check-hooks [--wsl <distro>] | run [--herdr] [--herdr-app [--this-computer]] [--wsl <distro>]..."),
    }
}

fn state_name(s: HookState) -> String {
    serde_json::to_value(s).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// `--hook-binary <path>`: use the app binary (`<path> hook <state>`) instead of `aitl-hook`.
fn hook_binary(args: &[String]) -> Option<String> {
    args.windows(2).find(|w| w[0] == "--hook-binary").map(|w| w[1].clone())
}

/// Native command: the aitl-hook binary next to this one, or the app binary in
/// hook mode. Forward slashes and no quotes (when the path has no spaces) work
/// in both sh and PowerShell.
fn native_command(s: HookState, app: Option<&str>) -> String {
    let (exe, sub) = match app {
        Some(a) => (std::path::PathBuf::from(a), "hook "),
        None => {
            let me = std::env::current_exe().expect("current exe");
            (me.with_file_name(if cfg!(windows) { "aitl-hook.exe" } else { "aitl-hook" }), "")
        }
    };
    let path = exe.display().to_string().replace('\\', "/");
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    format!("{path} {sub}{} {}", state_name(s), merge::MARKER)
}

fn wsl_command(s: HookState) -> String {
    format!("~/.config/aitl/hook {} {}", state_name(s), merge::MARKER)
}

fn hooks(action: Action, wsl: &[String], app: Option<String>) {
    if wsl.is_empty() {
        let loc = locations::native();
        let desired = merge::desired_hooks(|s| native_command(s, app.as_deref()));
        println!("{} -> {:?}", loc.settings_path().display(), apply(&loc, action, &desired));
        return;
    }
    #[cfg(windows)]
    let running = aitl_sources::wsl::distros::list_running().unwrap_or_default();
    #[cfg(not(windows))]
    let running: Vec<String> = Vec::new();
    for d in wsl {
        match locations::wsl(d, &running) {
            Some(loc) => println!("{} -> {:?}", loc.settings_path().display(), apply(&loc, action, &merge::desired_hooks(wsl_command))),
            None => println!("{d}: not running (or not on Windows); nothing touched"),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn run(herdr: bool, herdr_app: bool, machines: Machines, wsl: Vec<String>) {
    let (tx, rx) = mpsc::channel();
    let cfg = SourcesConfig { herdr_enabled: herdr, herdr_app_enabled: herdr_app, herdr_app_machines: machines, wsl_distros: wsl, endpoint: None };
    let _hub = start(cfg, tx).expect("start sources");
    let mut core = Core::new(Config { herdr_enabled: herdr, herdr_app_enabled: herdr_app, ..Config::default() });
    let mut wake: Option<u64> = None;
    println!("running (herdr: {herdr}, herdr app: {herdr_app}); Ctrl+C to stop");
    print_effects(core.update(Message::Tick, now_ms()), &mut wake);
    loop {
        let wait = wake.map(|w| w.saturating_sub(now_ms())).unwrap_or(60_000);
        let msg = match rx.recv_timeout(Duration::from_millis(wait.max(1))) {
            Ok(m) => {
                println!("  <- {}", describe(&m));
                m
            }
            Err(RecvTimeoutError::Timeout) => Message::Tick,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if matches!(msg, Message::Tick) {
            wake = None;
        }
        print_effects(core.update(msg, now_ms()), &mut wake);
    }
}

fn describe(m: &Message) -> String {
    match m {
        Message::Hook(h) => format!("hook {:?} {} ({}) ws={:?}", h.kind, h.project, h.session_id.chars().take(8).collect::<String>(), h.workspaces),
        Message::WorkspaceEvent(w, p) => format!("{w:?} {} {:?} agent={:?} ({})", p.pane_id, p.status, p.agent, p.name),
        Message::WorkspaceSnapshot(w, ps) => format!(
            "{w:?} snapshot: {} terminal(s), {} with an agent",
            ps.len(),
            ps.iter().filter(|p| p.agent.is_some()).count()
        ),
        other => format!("{other:?}"),
    }
}

fn print_effects(effects: Vec<Effect>, wake: &mut Option<u64>) {
    for e in effects {
        match e {
            Effect::Light(l) => println!("LIGHT {}", l.map(|c| format!("{c:?}")).unwrap_or_else(|| "off".into())),
            Effect::WakeAt(t) => *wake = Some(t),
            Effect::Alert(s) => println!("ALERT {s:?}"),
            Effect::Tray(v) => {
                let h = match &v.headline {
                    Headline::NeedsYou { name } => format!("Needs you: {name}"),
                    Headline::YourMove { name } => format!("Your move: {name}"),
                    Headline::AllWorking { count } => format!("All working ({count})"),
                    Headline::AllQuiet => "All quiet".into(),
                };
                let rows: Vec<String> = v.rows.iter().map(|r| format!("{}={:?}{}", r.name, r.status, if r.acknowledged { "(ack)" } else { "" })).collect();
                println!("TRAY  {h}  [{}]", rows.join(", "));
            }
        }
    }
}
