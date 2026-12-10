//! Pure JSON edits of settings.json. Our hooks are recognised only by the `--aitl-v1` marker.

use crate::wire::HookState;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// Every command we write contains this token; nothing else identifies our hooks.
pub const MARKER: &str = "--aitl-v1";
/// Seconds Claude Code waits for a hook.
const TIMEOUT: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookStatus {
    Installed,
    NotInstalled,
    NeedsRepair,
}

/// The hook table from the spec. `command_for` must return a command containing `MARKER`.
pub fn desired_hooks(command_for: impl Fn(HookState) -> String) -> Value {
    let entry = |matcher: Option<&str>, state: HookState| {
        let command = command_for(state);
        debug_assert!(command.contains(MARKER), "hook command must carry the marker");
        let mut g = json!({ "hooks": [{ "type": "command", "command": command, "timeout": TIMEOUT }] });
        if let Some(m) = matcher {
            g["matcher"] = json!(m);
        }
        json!([g])
    };
    json!({
        "UserPromptSubmit": entry(None, HookState::Working),
        "PostToolUse": entry(Some("*"), HookState::Working),
        "Notification": entry(Some("permission_prompt"), HookState::Blocked),
        // The Claude app's Code tab asks for permission in its own window, so the
        // Notification above never fires there; this one does, as the question opens
        // ("ask": the app waits a moment, as the Claude app answers some at once).
        "PermissionRequest": entry(Some("*"), HookState::Ask),
        "Stop": entry(None, HookState::Done),
        "StopFailure": entry(None, HookState::Done),
        "SessionEnd": entry(None, HookState::End),
    })
}

fn is_ours(hook: &Value) -> bool {
    hook.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(MARKER))
}

/// (event, matcher, command) for every marked hook in a `hooks` table.
fn marked(hooks: &Value) -> BTreeSet<(String, String, String)> {
    let mut set = BTreeSet::new();
    for (event, groups) in hooks.as_object().into_iter().flatten() {
        for g in groups.as_array().into_iter().flatten() {
            let matcher = g.get("matcher").and_then(Value::as_str).unwrap_or("").to_string();
            for h in g.get("hooks").and_then(Value::as_array).into_iter().flatten().filter(|h| is_ours(h)) {
                let cmd = h.get("command").and_then(Value::as_str).unwrap_or("").to_string();
                set.insert((event.clone(), matcher.clone(), cmd));
            }
        }
    }
    set
}

/// Installed: exactly the desired hooks. NotInstalled: none of ours. Otherwise NeedsRepair.
pub fn status(settings: &Value, desired: &Value) -> HookStatus {
    let ours = marked(settings.get("hooks").unwrap_or(&Value::Null));
    if ours.is_empty() {
        HookStatus::NotInstalled
    } else if ours == marked(desired) {
        HookStatus::Installed
    } else {
        HookStatus::NeedsRepair
    }
}

/// Events added after the first release, newest last. An install holding exactly
/// today's set minus the events added since its version is an older install.
const ADDED_LATER: &[&str] = &["PermissionRequest"];

/// True when our hooks are exactly what an older version installed (today's set
/// without the events added since). Safe to bring up to date without asking. A
/// hook that points elsewhere (a moved app) or one the person deleted isn't: those
/// need the person.
pub fn is_outdated(settings: &Value, desired: &Value) -> bool {
    let ours = marked(settings.get("hooks").unwrap_or(&Value::Null));
    let want = marked(desired);
    (0..ADDED_LATER.len()).any(|since| {
        let older: BTreeSet<_> = want.iter().filter(|(event, _, _)| !ADDED_LATER[since..].contains(&event.as_str())).cloned().collect();
        !older.is_empty() && ours == older
    })
}

/// Replaces our hooks with `desired`, leaving every other key and hook as it was.
pub fn install(settings: Value, desired: &Value) -> Value {
    let mut s = remove(settings);
    if !s.is_object() {
        s = json!({});
    }
    let root = s.as_object_mut().expect("object");
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    if !hooks.is_object() {
        *hooks = json!({});
    }
    let table = hooks.as_object_mut().expect("object");
    for (event, groups) in desired.as_object().into_iter().flatten() {
        let list = table.entry(event.clone()).or_insert_with(|| json!([]));
        if let (Some(list), Some(new)) = (list.as_array_mut(), groups.as_array()) {
            list.extend(new.iter().cloned());
        }
    }
    s
}

/// Drops our hooks, then any group, event or `hooks` table left empty by that.
pub fn remove(mut settings: Value) -> Value {
    let Some(root) = settings.as_object_mut() else { return settings };
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return settings };
    let mut kept = Map::new();
    for (event, groups) in std::mem::take(hooks) {
        let Some(groups) = groups.as_array() else {
            kept.insert(event, groups);
            continue;
        };
        let mut new_groups = Vec::new();
        for g in groups {
            let Some(list) = g.get("hooks").and_then(Value::as_array) else {
                new_groups.push(g.clone());
                continue;
            };
            let had_ours = list.iter().any(is_ours);
            let left: Vec<Value> = list.iter().filter(|h| !is_ours(h)).cloned().collect();
            if !had_ours {
                new_groups.push(g.clone());
            } else if !left.is_empty() {
                let mut g = g.clone();
                g["hooks"] = Value::Array(left);
                new_groups.push(g);
            }
        }
        if !new_groups.is_empty() {
            kept.insert(event, Value::Array(new_groups));
        }
    }
    *hooks = kept;
    if hooks.is_empty() {
        root.shift_remove("hooks"); // keeps the order of the remaining keys
    }
    settings
}
