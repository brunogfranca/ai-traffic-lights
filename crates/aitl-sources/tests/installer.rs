use aitl_sources::installer::locations::{wsl, Location};
use aitl_sources::installer::merge::{desired_hooks, install, is_outdated, remove, status, HookStatus};
use aitl_sources::installer::{apply, Action, InstallError};
use aitl_sources::wire::HookState;
use serde_json::{json, Value};
use std::path::PathBuf;

fn cmd(s: HookState) -> String {
    format!("/opt/aitl/aitl-hook {} --aitl-v1", serde_json::to_value(s).unwrap().as_str().unwrap())
}

fn desired() -> Value {
    desired_hooks(cmd)
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aitl-installer-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn herdr_settings() -> Value {
    json!({
        "hooks": { "SessionStart": [{ "matcher": "startup", "hooks": [{ "type": "command", "command": "bash herdr.sh session" }] }] },
        "statusLine": { "type": "command", "command": "python3 x.py" },
        "enabledPlugins": { "a@b": true }
    })
}

#[test]
fn desired_hooks_cover_the_spec_table() {
    let d = desired();
    for (event, matcher, state) in [("UserPromptSubmit", None, "working"), ("PostToolUse", Some("*"), "working"),
        ("Notification", Some("permission_prompt"), "blocked"), ("PermissionRequest", Some("*"), "ask"), ("Stop", None, "done"), ("StopFailure", None, "done"), ("SessionEnd", None, "end")] {
        let g = &d[event][0];
        assert_eq!(g.get("matcher").and_then(Value::as_str), matcher, "{event}");
        assert!(g["hooks"][0]["command"].as_str().unwrap().contains(&format!(" {state} --aitl-v1")), "{event}");
        assert_eq!(g["hooks"][0]["timeout"], 10);
    }
    assert!(d.get("Notification").unwrap().as_array().unwrap().len() == 1);
}

#[test]
fn install_keeps_other_hooks_and_keys() {
    let s = install(herdr_settings(), &desired());
    assert_eq!(s["hooks"]["SessionStart"], herdr_settings()["hooks"]["SessionStart"]);
    assert_eq!(s["statusLine"], herdr_settings()["statusLine"]);
    assert_eq!(s["enabledPlugins"], herdr_settings()["enabledPlugins"]);
    assert_eq!(status(&s, &desired()), HookStatus::Installed);
}

#[test]
fn install_twice_is_idempotent() {
    let once = install(herdr_settings(), &desired());
    assert_eq!(install(once.clone(), &desired()), once);
}

#[test]
fn remove_drops_only_marked_hooks_and_empty_groups() {
    let mut s = install(herdr_settings(), &desired());
    // A user's own Stop hook in the same group as ours must survive.
    s["hooks"]["Stop"][0]["hooks"].as_array_mut().unwrap().push(json!({ "type": "command", "command": "say done" }));
    let r = remove(s);
    assert_eq!(r["hooks"]["Stop"][0]["hooks"], json!([{ "type": "command", "command": "say done" }]));
    assert!(r["hooks"].get("PostToolUse").is_none());
    assert_eq!(r["hooks"]["SessionStart"], herdr_settings()["hooks"]["SessionStart"]);
    assert_eq!(remove(install(json!({}), &desired())), json!({}));
}

#[test]
fn status_detects_partial_install_as_needs_repair() {
    let mut s = install(json!({}), &desired());
    assert_eq!(status(&json!({}), &desired()), HookStatus::NotInstalled);
    s["hooks"].as_object_mut().unwrap().remove("Stop");
    assert_eq!(status(&s, &desired()), HookStatus::NeedsRepair);
    let stale = install(json!({}), &desired_hooks(|st| cmd(st).replace("/opt/aitl", "/old/aitl")));
    assert_eq!(status(&stale, &desired()), HookStatus::NeedsRepair);
}

#[test]
fn install_into_missing_file_creates_it() {
    let d = dir("missing");
    let loc = Location::Native(d.join(".claude/settings.json"));
    assert_eq!(apply(&loc, Action::Install, &desired()).unwrap(), HookStatus::Installed);
    let written: Value = serde_json::from_str(&std::fs::read_to_string(d.join(".claude/settings.json")).unwrap()).unwrap();
    assert_eq!(status(&written, &desired()), HookStatus::Installed);
}

#[test]
fn unparsable_file_is_refused_and_untouched() {
    let d = dir("bad");
    let p = d.join("settings.json");
    std::fs::write(&p, "{ // comment\n}").unwrap();
    let before = std::fs::read(&p).unwrap();
    assert!(matches!(apply(&Location::Native(p.clone()), Action::Install, &desired()), Err(InstallError::Unparsable(_))));
    assert_eq!(std::fs::read(&p).unwrap(), before);
}

#[test]
fn backup_written_once_before_first_change() {
    let d = dir("backup");
    let p = d.join("settings.json");
    std::fs::write(&p, herdr_settings().to_string()).unwrap();
    apply(&Location::Native(p.clone()), Action::Install, &desired()).unwrap();
    let bak = d.join("settings.json.bak-aitl");
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), herdr_settings().to_string());
    apply(&Location::Native(p.clone()), Action::Remove, &desired()).unwrap();
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), herdr_settings().to_string(), "backup not overwritten");
    let restored: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!(restored, herdr_settings());
}

#[test]
fn check_never_writes() {
    let d = dir("check");
    let p = d.join("settings.json");
    assert_eq!(apply(&Location::Native(p.clone()), Action::Check, &desired()).unwrap(), HookStatus::NotInstalled);
    assert!(!p.exists());
}

#[test]
fn wsl_location_refuses_stopped_distro() {
    assert!(wsl("Ubuntu", &[]).is_none());
}

#[cfg(unix)]
#[test]
fn wsl_hook_script_sends_a_hook_line_and_exits_zero() {
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    let home = dir("script");
    let script = home.join("hook");
    std::fs::write(&script, aitl_sources::installer::WSL_HOOK_SH).unwrap();
    let run = |home: &PathBuf| {
        let mut c = Command::new("sh").arg(&script).arg("blocked").env("HOME", home).env("HERDR_PANE_ID", "w5:p1").env("HC_TERMINAL_ID", "t5")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(br#"{"session_id":"s9","cwd":"/home/u/dev/proj"}"#).unwrap();
        c.wait_with_output().unwrap()
    };
    // No app: exits 0 silently.
    let out = run(&home);
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
    // With the relay socket: one valid hook line.
    std::fs::create_dir_all(home.join(".cache/aitl")).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(home.join(".cache/aitl/hook.sock")).unwrap();
    let out = run(&home);
    assert!(out.status.success());
    let (conn, _) = listener.accept().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(conn).read_line(&mut line).unwrap();
    let l = aitl_sources::wire::decode(&line).expect("valid hook line");
    assert_eq!((l.state, l.session_id.as_str(), l.cwd.as_str(), l.herdr_pane.as_deref()), (HookState::Blocked, "s9", "/home/u/dev/proj", Some("w5:p1")));
    assert_eq!(l.hc_terminal.as_deref(), Some("t5"), "HC_TERMINAL_ID forwarded");
}

#[test]
fn install_then_remove_restores_the_original_bytes_and_key_order() {
    let d = dir("order");
    let p = d.join("settings.json");
    // Keys deliberately not alphabetical, pretty-printed like Claude Code writes it.
    let original = "{\n  \"tui\": \"fullscreen\",\n  \"hooks\": {\n    \"SessionStart\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"bash herdr.sh\"\n          }\n        ]\n      }\n    ]\n  },\n  \"agentPushNotifEnabled\": true\n}\n";
    std::fs::write(&p, original).unwrap();
    apply(&Location::Native(p.clone()), Action::Install, &desired()).unwrap();
    let installed = std::fs::read_to_string(&p).unwrap();
    assert!(installed.find("\"tui\"").unwrap() < installed.find("\"agentPushNotifEnabled\"").unwrap(), "key order kept:\n{installed}");
    apply(&Location::Native(p.clone()), Action::Remove, &desired()).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), original);
}

#[cfg(unix)]
#[test]
fn wsl_hook_script_handles_large_stdin() {
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    let home = dir("bigstdin");
    let script = home.join("hook");
    std::fs::write(&script, aitl_sources::installer::WSL_HOOK_SH).unwrap();
    std::fs::create_dir_all(home.join(".cache/aitl")).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(home.join(".cache/aitl/hook.sock")).unwrap();
    let big = format!(r#"{{"session_id":"big","cwd":"/x/p","tool_response":"{}"}}"#, "y".repeat(300_000));
    let mut c = Command::new("sh").arg(&script).arg("working").env("HOME", &home)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(big.as_bytes()).unwrap();
    assert!(c.wait_with_output().unwrap().status.success());
    // Don't hang if no line was sent: poll for up to 3 s.
    listener.set_nonblocking(true).unwrap();
    let start = std::time::Instant::now();
    let conn = loop {
        match listener.accept() {
            Ok((c, _)) => break c,
            Err(_) if start.elapsed() < std::time::Duration::from_secs(3) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => panic!("no hook line arrived for a large stdin: {e}"),
        }
    };
    conn.set_nonblocking(false).unwrap();
    let mut line = String::new();
    std::io::BufReader::new(conn).read_line(&mut line).unwrap();
    assert_eq!(aitl_sources::wire::decode(&line).unwrap().session_id, "big");
}

#[cfg(unix)]
#[test]
fn symlinked_settings_stay_a_symlink() {
    let d = dir("symlink");
    let real = d.join("dotfiles-settings.json");
    std::fs::write(&real, "{}").unwrap();
    let link = d.join("settings.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    apply(&Location::Native(link.clone()), Action::Install, &desired()).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "link kept");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&real).unwrap()).unwrap();
    assert_eq!(status(&v, &desired()), HookStatus::Installed, "real file updated");
}

#[test]
fn embedded_scripts_have_unix_line_endings() {
    assert!(!aitl_sources::installer::WSL_HOOK_SH.contains('\r'));
    assert!(!aitl_sources::wsl::mux::RELAY_PY.contains('\r'));
}

/// Hooks from an older version: only the events it installed, with today's commands.
fn older_install() -> Value {
    let mut old = desired();
    old.as_object_mut().unwrap().shift_remove("PermissionRequest");
    install(herdr_settings(), &old)
}

#[test]
fn an_older_complete_set_is_outdated_and_upgrades() {
    let s = older_install();
    assert_eq!(status(&s, &desired()), HookStatus::NeedsRepair);
    assert!(is_outdated(&s, &desired()));
    let up = apply_upgrade(s);
    assert_eq!(status(&up, &desired()), HookStatus::Installed);
}

fn apply_upgrade(s: Value) -> Value {
    let p = dir("upgrade").join("settings.json");
    std::fs::write(&p, serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(apply(&Location::Native(p.clone()), Action::Upgrade, &desired()).unwrap(), HookStatus::Installed);
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
}

#[test]
fn only_an_older_set_is_outdated() {
    assert!(!is_outdated(&json!({}), &desired()), "nothing installed");
    assert!(!is_outdated(&install(json!({}), &desired()), &desired()), "already current");
    let moved = install(json!({}), &desired_hooks(|st| cmd(st).replace("/opt/aitl", "/old/aitl")));
    assert!(!is_outdated(&moved, &desired()), "a hook pointing elsewhere needs the person, not a quiet fix");
    let mut trimmed = older_install();
    trimmed["hooks"].as_object_mut().unwrap().shift_remove("PostToolUse");
    assert!(!is_outdated(&trimmed, &desired()), "a hook the person deleted isn't put back quietly");
}

#[test]
fn upgrade_leaves_anything_but_an_older_set_alone() {
    let p = dir("upgrade-none").join("settings.json");
    let moved = install(herdr_settings(), &desired_hooks(|st| cmd(st).replace("/opt/aitl", "/old/aitl")));
    std::fs::write(&p, serde_json::to_string(&moved).unwrap()).unwrap();
    assert_eq!(apply(&Location::Native(p.clone()), Action::Upgrade, &desired()).unwrap(), HookStatus::NeedsRepair);
    let after: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!(after, moved);
    let q = dir("upgrade-missing").join("settings.json");
    assert_eq!(apply(&Location::Native(q.clone()), Action::Upgrade, &desired()).unwrap(), HookStatus::NotInstalled);
    assert!(!q.exists(), "upgrade never creates a settings file");
}
