//! The rules engine: `Core::update(message, now_ms) -> effects`.

use std::collections::HashMap;

use crate::types::*;

/// Shown when a Claude hook carries no project name.
const UNNAMED_CLAUDE: &str = "Claude session";

/// What the core remembers about one session.
#[derive(Debug, Clone)]
struct Session {
    name: String,
    agent: String,
    status: Status,
    since_ms: u64,
    last_seen_ms: u64,
    acknowledged: bool,
}

pub struct Core {
    config: Config,
    sessions: HashMap<SessionKey, Session>,
    /// Latest known state of every Herdr pane, used by the ownership rule.
    herdr_panes: HashMap<String, HerdrPane>,
    /// Last view sent to the shell, so unchanged views aren't re-sent.
    last_view: Option<TrayView>,
}

impl Core {
    pub fn new(config: Config) -> Core {
        Core { config, sessions: HashMap::new(), herdr_panes: HashMap::new(), last_view: None }
    }

    /// Applies one message at time `now_ms` and returns what the shell should do.
    pub fn update(&mut self, msg: Message, now_ms: u64) -> Vec<Effect> {
        match msg {
            Message::Hook(ev) => self.on_hook(ev, now_ms),
            Message::HerdrEvent(p) => self.on_herdr_pane(p, now_ms),
            Message::HerdrSnapshot(panes) => self.on_herdr_snapshot(panes, now_ms),
            Message::HerdrDisconnected => {
                self.herdr_panes.clear();
                self.sessions.retain(|k, _| k.source != Source::Herdr);
            }
            Message::DismissAll | Message::Tick | Message::SetConfig(_) => {}
        }
        self.effects()
    }

    /// The popover's current content.
    pub fn view(&self) -> TrayView {
        let mut rows: Vec<SessionRow> = self
            .sessions
            .iter()
            .map(|(k, s)| SessionRow {
                key: k.clone(),
                name: s.name.clone(),
                agent: s.agent.clone(),
                status: s.status,
                since_ms: s.since_ms,
                acknowledged: s.acknowledged,
            })
            .collect();
        // Most urgent first; within a status, oldest first. `Reverse` flips the rank order.
        rows.sort_by_key(|r| (std::cmp::Reverse(r.status.rank()), r.since_ms));
        TrayView { headline: Headline::AllQuiet, rows }
    }

    fn effects(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        let view = self.view();
        if self.last_view.as_ref() != Some(&view) {
            self.last_view = Some(view.clone());
            out.push(Effect::Tray(view));
        }
        out
    }

    fn on_hook(&mut self, ev: HookEvent, now: u64) {
        let key = SessionKey { source: Source::Claude, id: ev.session_id };
        let status = match ev.kind {
            HookKind::End => {
                self.sessions.remove(&key);
                return;
            }
            HookKind::Status(s) => s,
        };
        if self.owned_by_herdr(ev.herdr_pane.as_deref()) {
            return;
        }
        let name = if ev.project.is_empty() { UNNAMED_CLAUDE.to_string() } else { ev.project };
        self.upsert(key, name, "claude".to_string(), status, now);
    }

    /// The ownership rule: Herdr owns a Claude session running in one of its
    /// panes, but only if Herdr is enabled and confirms an agent in that pane.
    fn owned_by_herdr(&self, pane: Option<&str>) -> bool {
        let Some(pane) = pane else { return false };
        self.config.herdr_enabled
            && self.herdr_panes.get(pane).is_some_and(|p| p.agent.is_some())
    }

    fn on_herdr_pane(&mut self, p: HerdrPane, now: u64) {
        let key = SessionKey { source: Source::Herdr, id: p.pane_id.clone() };
        let status = match (&p.agent, p.status) {
            (_, HerdrStatus::Unknown) => None,
            (None, _) | (_, HerdrStatus::Idle) => {
                self.sessions.remove(&key);
                None
            }
            (Some(_), HerdrStatus::Working) => Some(Status::Working),
            (Some(_), HerdrStatus::Blocked) => Some(Status::Blocked),
            (Some(_), HerdrStatus::Done) => Some(Status::Done),
        };
        if let (Some(status), Some(agent)) = (status, p.agent.clone()) {
            self.upsert(key, p.name.clone(), agent, status, now);
        }
        self.herdr_panes.insert(p.pane_id.clone(), p);
    }

    fn on_herdr_snapshot(&mut self, panes: Vec<HerdrPane>, now: u64) {
        self.herdr_panes.clear();
        let present: Vec<String> = panes.iter().map(|p| p.pane_id.clone()).collect();
        self.sessions.retain(|k, _| k.source != Source::Herdr || present.contains(&k.id));
        for p in panes {
            self.on_herdr_pane(p, now);
        }
    }

    /// Inserts or updates a session. A new status resets `since_ms` and the
    /// acknowledgement; repeating the current status only refreshes `last_seen_ms`.
    fn upsert(&mut self, key: SessionKey, name: String, agent: String, status: Status, now: u64) {
        match self.sessions.get_mut(&key) {
            Some(s) if s.status == status => {
                s.last_seen_ms = now;
                s.name = name;
            }
            Some(s) => {
                s.status = status;
                s.since_ms = now;
                s.last_seen_ms = now;
                s.acknowledged = false;
                s.name = name;
            }
            None => {
                let s = Session { name, agent, status, since_ms: now, last_seen_ms: now, acknowledged: false };
                self.sessions.insert(key, s);
            }
        }
    }
}
