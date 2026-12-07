//! The one-line JSON message a hook sends to the app.

use aitl_core::{HookEvent, HookKind, Message, Status, Workspace};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Current wire version.
pub const VERSION: u8 = 1;
/// Lines longer than this are rejected (a hook line is a few hundred bytes).
pub const MAX_LINE: usize = 64 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HookState {
    Working,
    Blocked,
    Done,
    End,
}

impl FromStr for HookState {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "working" => Ok(HookState::Working),
            "blocked" => Ok(HookState::Blocked),
            "done" => Ok(HookState::Done),
            "end" => Ok(HookState::End),
            other => Err(format!("unknown hook state: {other}")),
        }
    }
}

/// One hook call as sent to the app.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct HookLine {
    pub v: u8,
    pub state: HookState,
    pub session_id: String,
    pub cwd: String,
    pub herdr_pane: Option<String>,
}

/// One line of JSON, no trailing newline.
pub fn encode(line: &HookLine) -> String {
    serde_json::to_string(line).unwrap_or_default()
}

/// `None` for invalid JSON, another version, or an oversized line.
pub fn decode(s: &str) -> Option<HookLine> {
    if s.len() > MAX_LINE {
        return None;
    }
    let line: HookLine = serde_json::from_str(s.trim()).ok()?;
    (line.v == VERSION).then_some(line)
}

/// Last non-empty path component, for `/` and `\` separators.
fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or("")
}

impl From<HookLine> for Message {
    fn from(l: HookLine) -> Message {
        let kind = match l.state {
            HookState::Working => HookKind::Status(Status::Working),
            HookState::Blocked => HookKind::Status(Status::Blocked),
            HookState::Done => HookKind::Status(Status::Done),
            HookState::End => HookKind::End,
        };
        Message::Hook(HookEvent {
            session_id: l.session_id,
            project: basename(&l.cwd).to_string(),
            kind,
            workspaces: l.herdr_pane.map(|p| vec![(Workspace::Herdr, p)]).unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(state: HookState, cwd: &str) -> HookLine {
        HookLine { v: 1, state, session_id: "s1".into(), cwd: cwd.into(), herdr_pane: Some("w5:p1".into()) }
    }

    #[test]
    fn round_trip() {
        let l = line(HookState::Working, "/x/proj");
        assert_eq!(decode(&encode(&l)), Some(l));
    }

    #[test]
    fn decode_rejects_garbage_wrong_version_and_huge_lines() {
        assert_eq!(decode("{"), None);
        let mut l = line(HookState::Done, "/x");
        l.v = 2;
        assert_eq!(decode(&encode(&l)), None);
        let huge = format!("{{\"v\":1,\"state\":\"done\",\"session_id\":\"{}\",\"cwd\":\"\",\"herdr_pane\":null}}", "a".repeat(70_000));
        assert_eq!(decode(&huge), None);
    }

    #[test]
    fn into_message_uses_cwd_basename() {
        let m: Message = line(HookState::Blocked, "/home/b/dev/ibe-back").into();
        let Message::Hook(ev) = m else { panic!("not a hook") };
        assert_eq!(ev.project, "ibe-back");
        assert_eq!(ev.kind, HookKind::Status(Status::Blocked));
        assert_eq!(ev.workspaces, vec![(Workspace::Herdr, "w5:p1".to_string())]);
    }

    #[test]
    fn windows_cwd_basename() {
        let Message::Hook(ev) = line(HookState::Working, "C:\\Users\\b\\dev\\ajenda\\").into() else { panic!() };
        assert_eq!(ev.project, "ajenda");
    }

    #[test]
    fn end_state_maps_to_hook_end() {
        let Message::Hook(ev) = line(HookState::End, "/x").into() else { panic!() };
        assert_eq!(ev.kind, HookKind::End);
    }
}
