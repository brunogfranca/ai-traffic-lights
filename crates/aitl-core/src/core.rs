//! The rules engine: `Core::update(message, now_ms) -> effects`.

use std::collections::HashMap;

use crate::light::{blink_frame, blinks, holds_settled, scale, BLINK_STEP_MS};
use crate::types::*;

/// Shown when a Claude hook carries no project name.
const UNNAMED_CLAUDE: &str = "Claude session";
/// A Claude session silent in Working this long is treated as crashed.
const WORKING_TTL_MS: u64 = 600_000;

/// What the core remembers about one session.
#[derive(Debug, Clone)]
struct Session {
    name: String,
    agent: String,
    status: Status,
    since_ms: u64,
    last_seen_ms: u64,
    acknowledged: bool,
    /// Workspace terminals a Claude session ran in, so a workspace manager can take it over later.
    workspaces: Vec<(Workspace, String)>,
}

/// A blink in progress: announces the newest status change.
#[derive(Debug, Clone, Copy)]
struct Blink {
    base: Rgb,
    started_ms: u64,
}

pub struct Core {
    config: Config,
    sessions: HashMap<SessionKey, Session>,
    /// Latest known state of every workspace terminal, used by the ownership rule.
    panes: HashMap<(Workspace, String), HerdrPane>,
    /// Last view sent to the shell, so unchanged views aren't re-sent.
    last_view: Option<TrayView>,
    /// Last wake-up time requested, so the same request isn't repeated.
    last_wake: Option<u64>,
    blink: Option<Blink>,
    /// Last light sent to the shell; `None` means nothing sent yet.
    last_light: Option<Option<Rgb>>,
    /// Alerts announced since the last batch of effects.
    alerts: Vec<Status>,
    /// Permission questions not yet shown: the hook, when it was asked, when it shows.
    asks: HashMap<SessionKey, (HookEvent, u64, u64)>,
    /// Replies ended while background tasks run: the hook, and when it counts as Done.
    pending_done: HashMap<SessionKey, (HookEvent, u64)>,
}

impl Core {
    pub fn new(config: Config) -> Core {
        let config = Config {
            light: config.light.clamped(),
            ..config
        };
        Core {
            config,
            sessions: HashMap::new(),
            panes: HashMap::new(),
            last_view: None,
            last_wake: None,
            blink: None,
            last_light: None,
            alerts: Vec::new(),
            asks: HashMap::new(),
            pending_done: HashMap::new(),
        }
    }

    /// Applies one message at time `now_ms` and returns what the shell should do.
    pub fn update(&mut self, msg: Message, now_ms: u64) -> Vec<Effect> {
        match msg {
            Message::Hook(ev) => self.on_hook(ev, now_ms),
            Message::WorkspaceEvent(w, p) => self.on_pane(w, p, now_ms),
            Message::WorkspaceSnapshot(w, panes) => self.on_snapshot(w, panes, now_ms),
            Message::WorkspaceDisconnected(w) => {
                self.panes.retain(|(pw, _), _| *pw != w);
                self.sessions.retain(|k, _| k.source != Source::from(w));
            }
            Message::DismissAll => {
                self.dismiss_all();
                self.blink = None;
            }
            Message::Tick => {
                self.show_due_asks(now_ms);
                self.show_due_done(now_ms);
                self.expire(now_ms);
                // The shell's one timer just fired (maybe early): always ask again.
                self.last_wake = None;
            }
            // A running blink keeps its timeline; frames pick up the new settings.
            // Workspace ownership applies to hook events from now on, not retroactively.
            Message::SetConfig(c) => {
                self.config = Config {
                    light: c.light.clamped(),
                    ..c
                }
            }
        }
        self.effects(now_ms)
    }

    /// The popover's current content.
    pub fn view(&self) -> TrayView {
        let mut rows: Vec<SessionRow> = self
            .sessions
            .iter()
            // Dismissed "done" rows are kept only to stay dismissed; they aren't shown.
            .filter(|(_, s)| !(s.status == Status::Done && s.acknowledged))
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
        // Ties (e.g. panes from one snapshot) fall back to the id, so rows don't reshuffle.
        rows.sort_by(|a, b| {
            (std::cmp::Reverse(a.status.rank()), a.since_ms, &a.key.id).cmp(&(
                std::cmp::Reverse(b.status.rank()),
                b.since_ms,
                &b.key.id,
            ))
        });
        let headline = self.headline();
        TrayView { headline, rows }
    }

    fn effects(&mut self, now: u64) -> Vec<Effect> {
        let mut out: Vec<Effect> = self.alerts.drain(..).map(Effect::Alert).collect();
        let light = self.current_light(now);
        if self.last_light != Some(light) {
            self.last_light = Some(light);
            out.push(Effect::Light(light));
        }
        let view = self.view();
        if self.last_view.as_ref() != Some(&view) {
            self.last_view = Some(view.clone());
            out.push(Effect::Tray(view));
        }
        let wake = self.next_wake(now);
        if let Some(w) = wake {
            if self.last_wake != Some(w) {
                out.push(Effect::WakeAt(w));
            }
        }
        self.last_wake = wake;
        out
    }

    /// Earliest time something changes without a new message.
    fn next_wake(&self, now: u64) -> Option<u64> {
        let expiry = self
            .sessions
            .iter()
            .filter(|(k, s)| expires(k, s))
            .map(|(_, s)| s.last_seen_ms + WORKING_TTL_MS + 1)
            .min();
        let blink_step = self.blink.map(|b| {
            let step = now.saturating_sub(b.started_ms) / BLINK_STEP_MS;
            b.started_ms + BLINK_STEP_MS * (step + 1)
        });
        let ask = self.asks.values().map(|(_, _, due)| *due).min();
        let done = self.pending_done.values().map(|(_, due)| *due).min();
        // `flatten` drops the `None`s, then the earliest time wins.
        [expiry, blink_step, ask, done].into_iter().flatten().min()
    }

    /// The running blink's frame, or else the settled light. Clears a finished blink.
    fn current_light(&mut self, now: u64) -> Option<Rgb> {
        if let Some(b) = self.blink {
            match blink_frame(b.base, &self.config.light, now.saturating_sub(b.started_ms)) {
                Some(frame) => return Some(frame),
                None => self.blink = None,
            }
        }
        self.settled_light()
    }

    /// The most urgent status that holds the light after blinking, dimmed.
    /// Acknowledged sessions and statuses in Off / Blink-then-off don't hold it.
    fn settled_light(&self) -> Option<Rgb> {
        let cfg = &self.config.light;
        self.sessions
            .values()
            .filter(|s| !s.acknowledged && holds_settled(cfg.mode(s.status)))
            .map(|s| s.status)
            .max_by_key(|st| st.rank())
            .map(|st| scale(st.base_rgb(), cfg.dimmed_pct))
    }

    /// Called when a session enters `status`: starts a blink if its mode blinks.
    fn announce(&mut self, status: Status, now: u64) {
        if status != Status::Working {
            self.alerts.push(status);
        }
        if blinks(self.config.light.mode(status)) {
            self.blink = Some(Blink {
                base: status.base_rgb(),
                started_ms: now,
            });
        }
    }

    fn headline(&self) -> Headline {
        // Acknowledged (dismissed) sessions don't drive the headline.
        // Ties on time fall back to the id, so the named session doesn't flicker.
        let live: Vec<(&SessionKey, &Session)> = self
            .sessions
            .iter()
            .filter(|(_, s)| !s.acknowledged)
            .collect();
        let of = |st: Status| live.iter().filter(move |(_, s)| s.status == st);
        if let Some((_, b)) = of(Status::Blocked).min_by_key(|(k, s)| (s.since_ms, &k.id)) {
            return Headline::NeedsYou {
                name: b.name.clone(),
            };
        }
        // Newest done wins; `Reverse` turns "latest time" into a minimum.
        if let Some((_, d)) =
            of(Status::Done).min_by_key(|(k, s)| (std::cmp::Reverse(s.since_ms), &k.id))
        {
            return Headline::YourMove {
                name: d.name.clone(),
            };
        }
        match of(Status::Working).count() {
            0 => Headline::AllQuiet,
            count => Headline::AllWorking { count },
        }
    }

    /// "I've seen it": done sessions go, waiting ones are acknowledged, working ones stay.
    /// Done rows from workspace managers are kept as acknowledged (and hidden), so a
    /// later snapshot repeating "done" doesn't bring them back; they return when the
    /// session's status changes.
    fn dismiss_all(&mut self) {
        self.sessions.retain(|k, s| s.status != Status::Done || k.source != Source::Claude);
        for s in self.sessions.values_mut() {
            if matches!(s.status, Status::Blocked | Status::Done) {
                s.acknowledged = true;
            }
        }
    }

    fn expire(&mut self, now: u64) {
        self.sessions
            .retain(|k, s| !(expires(k, s) && now.saturating_sub(s.last_seen_ms) > WORKING_TTL_MS));
    }

    fn on_hook(&mut self, mut ev: HookEvent, now: u64) {
        let key = SessionKey {
            source: Source::Claude,
            id: ev.session_id.clone(),
        };
        if ev.kind == HookKind::Ask {
            let already = self.sessions.get(&key).is_some_and(|s| s.status == Status::Blocked);
            if !already {
                // Wait to see if it's answered at once; a repeat keeps the first deadline.
                self.asks.entry(key).or_insert((ev, now, now + ASK_GRACE_MS));
                return;
            }
            ev.kind = HookKind::Status(Status::Blocked);
        }
        // Any news from the session replaces a pending Done; another background
        // stop starts a new wait.
        self.pending_done.remove(&key);
        if ev.kind == HookKind::Background {
            self.pending_done.insert(key.clone(), (ev.clone(), now + BACKGROUND_GRACE_MS));
            ev.kind = HookKind::Status(Status::Working);
        }
        // A question is settled by its own tool finishing, a new prompt, or the
        // session moving to Blocked, Done or End. Another tool finishing (a parallel
        // subagent's) doesn't answer it.
        let settles = match (&ev.kind, self.asks.get(&key)) {
            (HookKind::Status(Status::Working), Some((asked, _, _))) => ev.tool.is_none() || asked.tool.is_none() || ev.tool == asked.tool,
            _ => true,
        };
        if settles {
            self.asks.remove(&key);
        }
        let status = match ev.kind {
            HookKind::End => {
                self.sessions.remove(&key);
                return;
            }
            HookKind::Status(s) => s,
            HookKind::Ask | HookKind::Background => unreachable!("handled above"),
        };
        if self.owned_by_workspace(&ev.workspaces) {
            // A workspace manager reports this session; drop any row the hook made before it confirmed it.
            self.sessions.remove(&key);
            self.collapse_duplicates(&ev.workspaces);
            return;
        }
        let name = if ev.project.is_empty() {
            UNNAMED_CLAUDE.to_string()
        } else {
            ev.project
        };
        self.upsert(key, name, "claude".to_string(), status, ev.workspaces, now);
    }

    /// Questions still open after the grace now need you, dated from when they were asked.
    fn show_due_asks(&mut self, now: u64) {
        let due: Vec<SessionKey> = self.asks.iter().filter(|(_, (_, _, d))| *d <= now).map(|(k, _)| k.clone()).collect();
        for key in due {
            let Some((mut ev, asked, _)) = self.asks.remove(&key) else { continue };
            ev.kind = HookKind::Status(Status::Blocked);
            self.on_hook(ev, now);
            if let Some(s) = self.sessions.get_mut(&key) {
                if s.status == Status::Blocked && s.since_ms == now {
                    s.since_ms = asked;
                }
            }
        }
    }

    /// Still waiting on background tasks after the grace: Claude is done for now.
    fn show_due_done(&mut self, now: u64) {
        let due: Vec<SessionKey> = self.pending_done.iter().filter(|(_, (_, d))| *d <= now).map(|(k, _)| k.clone()).collect();
        for key in due {
            let Some((mut ev, _)) = self.pending_done.remove(&key) else { continue };
            ev.kind = HookKind::Status(Status::Done);
            self.on_hook(ev, now);
        }
    }

    /// The ownership rule: a workspace manager owns a Claude session running in
    /// one of its terminals, if that manager is enabled and confirms an agent there.
    fn owned_by_workspace(&self, workspaces: &[(Workspace, String)]) -> bool {
        workspaces.iter().any(|(w, id)| {
            self.config.workspace_enabled(*w)
                && self.panes.get(&(*w, id.clone())).is_some_and(|p| p.agent.is_some())
        })
    }

    /// If several enabled managers confirm terminals this hook ran in (a `herdr`
    /// CLI pane inside a Herdr app terminal), they report the same session:
    /// keep the Herdr app row and drop the others.
    fn collapse_duplicates(&mut self, workspaces: &[(Workspace, String)]) {
        let confirmed: Vec<&(Workspace, String)> = workspaces
            .iter()
            .filter(|(w, id)| self.config.workspace_enabled(*w) && self.panes.get(&(*w, id.clone())).is_some_and(|p| p.agent.is_some()))
            .collect();
        if confirmed.len() < 2 {
            return;
        }
        let keep = confirmed.iter().find(|(w, _)| *w == Workspace::HerdrApp).unwrap_or(&confirmed[0]);
        for (w, id) in confirmed.iter().filter(|c| **c != *keep) {
            self.sessions.remove(&SessionKey { source: Source::from(*w), id: id.clone() });
        }
    }

    fn on_pane(&mut self, w: Workspace, p: HerdrPane, now: u64) {
        let key = SessionKey {
            source: Source::from(w),
            id: p.pane_id.clone(),
        };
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
            self.upsert(key, p.name.clone(), agent, status, Vec::new(), now);
        }
        if p.agent.is_some() && self.config.workspace_enabled(w) {
            // The manager now confirms this terminal: it takes over Claude rows bound to it.
            let id = (w, p.pane_id.clone());
            self.sessions
                .retain(|k, s| !(k.source == Source::Claude && s.workspaces.contains(&id)));
        }
        self.panes.insert((w, p.pane_id.clone()), p);
    }

    fn on_snapshot(&mut self, w: Workspace, panes: Vec<HerdrPane>, now: u64) {
        self.panes.retain(|(pw, _), _| *pw != w);
        let present: Vec<String> = panes.iter().map(|p| p.pane_id.clone()).collect();
        let source = Source::from(w);
        self.sessions
            .retain(|k, _| k.source != source || present.contains(&k.id));
        for p in panes {
            self.on_pane(w, p, now);
        }
    }

    /// Inserts or updates a session. A new status resets `since_ms` and the
    /// acknowledgement; repeating the current status only refreshes `last_seen_ms`.
    fn upsert(
        &mut self,
        key: SessionKey,
        name: String,
        agent: String,
        status: Status,
        workspaces: Vec<(Workspace, String)>,
        now: u64,
    ) {
        let entered = !matches!(self.sessions.get(&key), Some(s) if s.status == status);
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
                let s = Session {
                    name,
                    agent,
                    status,
                    since_ms: now,
                    last_seen_ms: now,
                    acknowledged: false,
                    workspaces,
                };
                self.sessions.insert(key, s);
            }
        }
        if entered {
            self.announce(status, now);
        }
    }
}

/// Only Claude sessions in Working can expire: hooks may die without a final
/// event. Done/Blocked wait for the user; Herdr reports its own state.
fn expires(key: &SessionKey, s: &Session) -> bool {
    key.source == Source::Claude && s.status == Status::Working
}
