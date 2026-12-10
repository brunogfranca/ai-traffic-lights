//! Plain data types shared by the core and (later) the app shell and UI.

use serde::{Deserialize, Serialize};

/// An RGB colour, one byte per channel.
pub type Rgb = [u8; 3];

/// What a session is doing. "Idle" is not a status: it ends the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Status {
    Working,
    Done,
    Blocked,
}

impl Status {
    /// Higher means more urgent: Blocked > Done > Working.
    pub fn rank(self) -> u8 {
        match self {
            Status::Working => 1,
            Status::Done => 2,
            Status::Blocked => 3,
        }
    }

    /// Full-strength colour for this status.
    pub fn base_rgb(self) -> Rgb {
        match self {
            Status::Blocked => [255, 0, 0],
            Status::Done => [0, 255, 0],
            Status::Working => [255, 180, 0],
        }
    }
}

/// Where a session's events come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Claude,
    Herdr,
    HerdrApp,
}

/// A workspace manager: something that hosts agent terminals and reports
/// their status itself. It owns any Claude session running inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Workspace {
    /// The `herdr` CLI workspace (panes like `w5:p1`).
    Herdr,
    /// The Herdr desktop app's herdr-core (terminals like `t5` or `macbook/t5`).
    HerdrApp,
}

impl From<Workspace> for Source {
    fn from(w: Workspace) -> Source {
        match w {
            Workspace::Herdr => Source::Herdr,
            Workspace::HerdrApp => Source::HerdrApp,
        }
    }
}

/// Identifies one session: its source plus that source's own id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionKey {
    pub source: Source,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HookKind {
    Status(Status),
    /// A permission question: `Blocked`, but only if it's still open after
    /// `ASK_GRACE_MS`. The Claude app answers some by itself at once (permissions
    /// already granted), and those shouldn't blink or sound.
    Ask,
    /// Claude ended its reply with a background task still running: it picks up
    /// again by itself when the task finishes. `Working`, then `Done` only if it
    /// hasn't picked up after `BACKGROUND_GRACE_MS` (a dev server never finishes).
    Background,
    End,
}

/// How long a permission question must stay open before it means "Needs you".
pub const ASK_GRACE_MS: u64 = 1500;

/// How long Claude may wait on its background tasks before it counts as Done.
pub const BACKGROUND_GRACE_MS: u64 = 60_000;

/// One Claude Code hook call, as forwarded by the hook helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookEvent {
    pub session_id: String,
    pub project: String,
    pub kind: HookKind,
    /// Workspace terminals this hook ran inside (from `HERDR_PANE_ID` and/or
    /// `HC_TERMINAL_ID`, already qualified for the app's Herdr core).
    pub workspaces: Vec<(Workspace, String)>,
    /// The tool a question or a tool hook is about (`tool_name`), if any: a
    /// question is settled only by its own tool finishing, not a sibling's.
    #[serde(default)]
    pub tool: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HerdrStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

/// One workspace terminal (Herdr pane or Herdr app terminal), from an event or a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HerdrPane {
    pub pane_id: String,
    pub name: String,
    /// `None` when no agent runs in the pane.
    pub agent: Option<String>,
    pub status: HerdrStatus,
}

/// What the light does when a status takes over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightMode {
    BlinkThenDim,
    BlinkThenOff,
    Dim,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightConfig {
    /// "Max brightness" setting, percent.
    pub max_pct: u8,
    /// "Dimmed brightness" setting, percent: where the light settles.
    pub dimmed_pct: u8,
    pub blocked: LightMode,
    pub done: LightMode,
    pub working: LightMode,
}

impl Default for LightConfig {
    fn default() -> Self {
        LightConfig {
            max_pct: 100,
            dimmed_pct: 15,
            blocked: LightMode::BlinkThenDim,
            done: LightMode::BlinkThenDim,
            working: LightMode::Dim,
        }
    }
}

impl LightConfig {
    /// Keeps brightness in range: max 1..=100, dimmed 0..=max.
    pub fn clamped(self) -> LightConfig {
        let max_pct = self.max_pct.clamp(1, 100);
        let dimmed_pct = self.dimmed_pct.min(max_pct);
        LightConfig {
            max_pct,
            dimmed_pct,
            ..self
        }
    }

    /// The mode configured for a status.
    pub fn mode(&self, s: Status) -> LightMode {
        match s {
            Status::Blocked => self.blocked,
            Status::Done => self.done,
            Status::Working => self.working,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Config {
    pub herdr_enabled: bool,
    pub herdr_app_enabled: bool,
    pub light: LightConfig,
}

impl Config {
    pub fn workspace_enabled(&self, w: Workspace) -> bool {
        match w {
            Workspace::Herdr => self.herdr_enabled,
            Workspace::HerdrApp => self.herdr_app_enabled,
        }
    }
}

/// Everything the shell can tell the core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Message {
    Hook(HookEvent),
    WorkspaceEvent(Workspace, HerdrPane),
    WorkspaceSnapshot(Workspace, Vec<HerdrPane>),
    WorkspaceDisconnected(Workspace),
    DismissAll,
    Tick,
    SetConfig(Config),
}

/// The popover's big line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Headline {
    NeedsYou { name: String },
    YourMove { name: String },
    AllWorking { count: usize },
    AllQuiet,
}

/// One session as the popover lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRow {
    pub key: SessionKey,
    pub name: String,
    pub agent: String,
    pub status: Status,
    pub since_ms: u64,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayView {
    pub headline: Headline,
    pub rows: Vec<SessionRow>,
}

/// Everything the core asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Tray(TrayView),
    /// `None` turns the light off.
    Light(Option<Rgb>),
    /// Send `Message::Tick` at this time (ms). The shell keeps one timer: each
    /// `WakeAt` replaces the pending one. After every Tick the core asks again.
    WakeAt(u64),
    /// A session just started needing you (`Blocked`) or finished (`Done`): the shell
    /// may play that status's sound. Same moment a blink would start, whatever the
    /// light mode; never for `Working`. A snapshot repeating a known state doesn't
    /// alert; a first sighting (app start, Herdr reconnect) does, like a blink.
    Alert(Status),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_rank_orders_blocked_done_working() {
        assert!(Status::Blocked.rank() > Status::Done.rank());
        assert!(Status::Done.rank() > Status::Working.rank());
    }

    #[test]
    fn base_colours_match_spec() {
        assert_eq!(Status::Blocked.base_rgb(), [255, 0, 0]);
        assert_eq!(Status::Done.base_rgb(), [0, 255, 0]);
        assert_eq!(Status::Working.base_rgb(), [255, 180, 0]);
    }

    #[test]
    fn light_config_defaults_match_spec() {
        let c = LightConfig::default();
        assert_eq!((c.max_pct, c.dimmed_pct), (100, 15));
        assert_eq!(c.mode(Status::Blocked), LightMode::BlinkThenDim);
        assert_eq!(c.mode(Status::Done), LightMode::BlinkThenDim);
        assert_eq!(c.mode(Status::Working), LightMode::Dim);
    }
}
