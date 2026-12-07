# Plan 3b: Herdr App Source Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Read session status from the Herdr desktop app's herdr-core (all machines by default), generalise the core's "Herdr" to workspace managers, and match hooks to Herdr app terminals so nothing is counted twice.

**Architecture:** Builds on Plan 3 in the same branch (`plan-3-sources`). The core's Herdr messages become workspace-manager messages tagged `Workspace::{Herdr, HerdrApp}`. A new `herdr_app` module in `aitl-sources` speaks herdr-core's JSON-RPC (one `events.subscribe` connection to the local core: Unix socket or Windows named pipe), reuses the Plan 3 reconnect supervisor, and qualifies terminal ids (`t5` / `machine/t5`). Hook lines gain `hc_terminal`; the hub resolves it to the right Herdr app id using the core it came from.

**Tech Stack:** as Plan 3 (Rust, serde_json with `preserve_order`, interprocess 2, threads + channels).

**Spec:** `docs/superpowers/specs/2026-12-07-herdr-app-source-design.md` (addendum; binding) and the main design §5.1–5.2.

## Global Constraints

- herdr-core: JSON-RPC 2.0, newline-delimited. Requests `{"jsonrpc":"2.0","id":N,"method":"…","params":{…}}`. Read-only methods only: `rpc.discover`, `server.status`, `machine.list`, `events.subscribe`. Never call methods that run, send, kill or write.
- Sockets: Linux/WSL `/run/user/<uid>/herdr-core/default.sock`; macOS `~/.local/state/herdr-core/default/default.sock`; Windows named pipe `herdr-core-<USERNAME>-default.sock`; `HC_SOCKET` overrides all.
- Status mapping: working → `Working`; blocked → `Blocked`; done, error → `Done`; idle, clear, missing `status.app`, or `state: finished` → no session.
- Setting `herdr_app_machines`: `All` (default) | `ThisComputer`. "This computer" = the local core's own terminals + machines whose core id belongs to one of this PC's WSL distros.
- Row name: `title`, else last folder of `cwd`, else address; remote machines prefixed `"<machine> · "`.
- Protocol guard: if `rpc.discover`'s description doesn't contain "Protocol generation 1", don't subscribe; send `WorkspaceDisconnected(HerdrApp)` once and back off (Plan 4 shows "Herdr app version not supported").
- Hook wire format stays `v: 1`; new optional field `hc_terminal` (absent = `None`), so old hook scripts keep working.
- Everything in Plan 3's Global Constraints still applies (fail-open hooks, never boot WSL, marker `--aitl-v1`, owner new to Rust).

## Review Focus

- herdr-core sends a terminal whose `status` disappears or becomes `clear` while the session is open: the row must end, not stick. Test in Task 4.
- An aggregating core lists a remote machine that disconnects (its terminals vanish from events): rows for that machine end, other machines' rows stay. Test in Task 4.
- A hook with `HC_TERMINAL_ID` arrives before the Herdr app snapshot: the Claude row is replaced once the snapshot confirms the terminal (the Plan 2 takeover rule must work for `HerdrApp` too). Test in Task 2.
- Two workspace managers enabled and the same terminal has both `HERDR_PANE_ID` and `HC_TERMINAL_ID`: exactly one row. Test in Task 2.
- Unknown event types or fields from a newer 0.x core: ignored, never a panic. Test in Task 4.

---

### Task 1: Capture real herdr-core fixtures

**Files:**
- Create: `crates/aitl-sources/tests/fixtures/herdr_app/` — `snapshot.json` (an `events.subscribe` result), `event_status_working.json`, `event_status_done.json`, `event_created.json`, `event_finished.json` (whatever event shapes are observed), `server_status.json`, `machine_list.json`, `snapshot_aggregated.json` (from the Windows core, with `machine/tN` addresses), `README.md` (what was captured where; anything synthesised is labelled)

- [ ] **Step 1: Capture from the WSL core (read-only)** — an `events.subscribe` connection kept open across a few of this session's turns, plus one-off `server.status` and `machine.list`. Save each distinct message shape.
- [ ] **Step 2: Capture from the Windows core (read-only)** — `hc.exe events --json` for ~2 minutes while the owner sends one prompt in a Mac Claude terminal; `hc.exe machine ls`; `hc.exe ls --all`.
- [ ] **Step 3: Anonymise** — replace home paths and machine-specific ids that aren't needed (keep the WSL core id ↔ machine id pairing consistent but fake).
- [ ] **Step 4: Commit** — `git commit -m "test(sources): herdr-core fixtures from live captures"`

---

### Task 2: Core — workspace managers

**Files:**
- Modify: `crates/aitl-core/src/types.rs`, `crates/aitl-core/src/core.rs`, all `crates/aitl-core/tests/*.rs`, and every `aitl-sources` call site (`herdr/session.rs`, `herdr/supervisor.rs`, `wsl/supervisor.rs`, `hub.rs`, `wire.rs`, tests)

**Interfaces:**
- Produces (types.rs):
  - `enum Workspace { Herdr, HerdrApp }` (+ `Copy, Hash, Serialize, Deserialize`); `impl From<Workspace> for Source`
  - `enum Source { Claude, Herdr, HerdrApp }`
  - `HookEvent { session_id, project, kind, workspaces: Vec<(Workspace, String)> }` (replaces `herdr_pane`)
  - `Message::WorkspaceEvent(Workspace, HerdrPane)`, `Message::WorkspaceSnapshot(Workspace, Vec<HerdrPane>)`, `Message::WorkspaceDisconnected(Workspace)` (replace the three `Herdr*` variants)
  - `Config { herdr_enabled: bool, herdr_app_enabled: bool, light }` with `fn workspace_enabled(&self, w: Workspace) -> bool`
- Behaviour: identical rules per workspace (pane registry keyed by `(Workspace, id)`); a hook is owned if any `(w, id)` in `workspaces` has `w` enabled and that registry entry has an agent; takeover of earlier Claude rows when any enabled workspace confirms a pane.

- [ ] **Step 1: Mechanically port the 55 core tests** to the new names (`Workspace::Herdr` everywhere `Herdr*` was used); run `cargo test -p aitl-core` → compile errors.
- [ ] **Step 2: Add failing tests** (`tests/workspaces.rs`):

```rust
#[test] fn herdr_app_owns_hook_from_its_terminal() // HerdrApp snapshot t5 (agent claude-code); hook workspaces [(HerdrApp,"t5")] -> 1 row, source HerdrApp
#[test] fn hook_before_herdr_app_snapshot_is_taken_over()
#[test] fn either_manager_owning_the_terminal_gives_one_row() // both enabled; hook carries (Herdr,"w5:p1") and (HerdrApp,"t5"); only HerdrApp reports it -> 1 row
#[test] fn disconnect_of_one_manager_keeps_the_other() // WorkspaceDisconnected(Herdr) leaves HerdrApp rows
#[test] fn disabled_manager_does_not_own_hooks() // herdr_app_enabled false -> hook kept
```

- [ ] **Step 3: Implement the generalisation in `types.rs`/`core.rs`, then update `aitl-sources` call sites** (`HerdrSnapshot(p)` → `WorkspaceSnapshot(Workspace::Herdr, p)`, etc.; `wire.rs` fills `workspaces` from `herdr_pane` for now).
- [ ] **Step 4: Run** `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` (Linux and Windows) → all green.
- [ ] **Step 5: Commit** — `git commit -m "refactor(core): generalise Herdr to workspace managers; add HerdrApp"`

---

### Task 3: Hook lines carry `hc_terminal`

**Files:**
- Modify: `crates/aitl-sources/src/wire.rs`, `src/hook.rs`, `src/bin/aitl-hook.rs`, `src/installer/wsl_hook.sh`; tests in `wire.rs`, `tests/installer.rs`

**Interfaces:**
- `HookLine` gains `#[serde(default, skip_serializing_if = "Option::is_none")] pub hc_terminal: Option<String>`
- `build_line(state, stdin, herdr_pane, hc_terminal)`; the binary and WSL script read `HC_TERMINAL_ID`
- `pub fn to_message(line: HookLine, qualify_hc: impl Fn(&str) -> Option<String>) -> Message` — `workspaces` = `(Herdr, herdr_pane)` if set, plus `(HerdrApp, q)` if `hc_terminal` is set and `qualify_hc` returns `Some(q)`. `From<HookLine>` keeps working (no HerdrApp mapping).

- [ ] **Step 1: Failing tests:** `old_v1_line_without_hc_terminal_still_decodes`, `to_message_adds_qualified_herdr_app_workspace`, `wsl_hook_script_sends_hc_terminal` (script test sets `HC_TERMINAL_ID=t5`, decoded line has `hc_terminal == Some("t5")`).
- [ ] **Step 2: Run → fail. Step 3: Implement. Step 4: Run → pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): hook lines carry HC_TERMINAL_ID"`

---

### Task 4: herdr-core protocol

**Files:**
- Create: `crates/aitl-sources/src/herdr_app/mod.rs`, `herdr_app/protocol.rs`; Test: `tests/herdr_app_protocol.rs`

**Interfaces:**
- `pub fn request(id: u64, method: &str, params: Value) -> String`
- `pub enum Incoming { Snapshot(Vec<Terminal>), Changed(Terminal), Gone(String /* address */), Discover { generation_ok: bool }, Status { core_id: String, core_name: String }, Machines(Vec<(String /* id */, String /* name */)>), Heartbeat, Other }` and `pub fn parse(line: &str) -> Option<Incoming>` (shapes from Task 1 fixtures)
- `pub struct Terminal { pub address: String, pub title: Option<String>, pub cwd: Option<String>, pub live: bool, pub app: Option<String>, pub state: Option<String> }`
- `pub struct View { pub all_machines: bool, pub local_core_ids: Vec<String>, pub machines: HashMap<String /* name */, String /* core id */> }`
- `pub fn to_pane(t: &Terminal, view: &View) -> Option<HerdrPane>` — `None` if the terminal is filtered out by `view` (remote machine and `!all_machines`, unless its core id is in `local_core_ids`); otherwise a pane with the Global Constraints mapping (no `app`/idle/clear/finished → `agent: None`, status `Idle`)
- `pub fn machine_of(address: &str) -> Option<&str>` (`"macbook/t5"` → `Some("macbook")`)

- [ ] **Step 1: Failing tests:**

```rust
#[test] fn parses_snapshot_fixture() // terminals with address, title, status.app/state
#[test] fn parses_status_events_from_fixtures()
#[test] fn unknown_event_types_are_other()
#[test] fn discover_checks_protocol_generation()
#[test] fn to_pane_maps_states() // working/blocked/done/error/idle/clear/missing/finished
#[test] fn to_pane_names_remote_machines() // "macbook · ajenda-mobile-app-test"
#[test] fn this_computer_only_keeps_local_and_own_wsl_machines()
#[test] fn status_clear_ends_the_session() // Review Focus
#[test] fn terminals_of_a_disconnected_machine_end() // Gone for each of that machine's addresses (Review Focus)
```

- [ ] **Step 2: Run → fail. Step 3: Implement. Step 4: Run → pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): herdr-core protocol"`

---

### Task 5: herdr-core session, transports and reconnect

**Files:**
- Create: `crates/aitl-sources/src/herdr_app/session.rs`, `herdr_app/transport.rs`; Modify: `src/herdr/supervisor.rs` (make `supervise` generic over the session function); Test: `tests/herdr_app_unix.rs` (fake herdr-core on a temp Unix socket replying from Task 1 fixtures)

**Interfaces:**
- `pub fn socket_path() -> Endpoint` (per Global Constraints, `HC_SOCKET` first)
- `pub fn run_app_session(t: &mut dyn HerdrTransport, view: &Mutex<View>, out: &Sender<Message>, stop: &AtomicBool) -> SessionEnd` — `rpc.discover` (generation check) → `server.status` (local core id into `view.local_core_ids`) → `machine.list` → `events.subscribe` on one long-lived connection → `WorkspaceSnapshot(HerdrApp, panes)` then `WorkspaceEvent`s; recomputes on setting change
- Transport: reuse `HerdrTransport`/`Conn`; Unix via `UnixTransport { path }`; Windows via a new `PipeTransport { name }` (interprocess `GenericNamespaced`)
- `herdr::supervisor::supervise(make, session: impl FnMut(&mut dyn HerdrTransport, &Sender<Message>, &AtomicBool) -> SessionEnd, workspace: Workspace, out, stop, sleep)`

- [ ] **Step 1: Failing tests:** `app_session_sends_snapshot_then_events`, `wrong_protocol_generation_does_not_subscribe`, `quick_core_restart_resyncs_without_disconnect`, `core_down_sends_workspace_disconnected`.
- [ ] **Step 2: Run → fail. Step 3: Implement. Step 4: Run → pass (Linux); `[Windows]` build + clippy.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): herdr-core session with reconnect"`

---

### Task 6: WSL core ids and hook qualification

**Files:**
- Modify: `src/wsl/relay.py` (op `open` accepts `"target":"hc"` → connects to `$XDG_RUNTIME_DIR/herdr-core/default.sock`, else `/run/user/<uid>/herdr-core/default.sock`), `src/wsl/mux.rs` (`open_target(&str)`), `src/wsl/supervisor.rs` (after relay ready: `server.status` through an `hc` connection → this distro's core id, stored in a shared `HashMap<distro, core_id>`; hook lines from that relay are qualified with it), `src/hub.rs`
- Test: `tests/wsl_relay.rs` (`relay_opens_herdr_core_target`), `tests/hub.rs` (`hub_qualifies_hooks_by_core`)

**Interfaces:**
- `pub struct Qualifier { local_core_id, machines_by_core_id: HashMap<String, String> }` with `fn qualify(&self, core_id: &str, terminal: &str) -> Option<String>` — `terminal` if `core_id == local_core_id`, else `"<machine>/<terminal>"`, else `None`
- Native hooks are qualified with the local core id; relay hooks with their distro's core id.

- [ ] **Step 1: Failing tests** (above + `qualify_maps_wsl_core_to_machine_name`). **Step 2: Run → fail. Step 3: Implement. Step 4: Run → pass; `[Windows]` build + clippy.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): map hooks to Herdr app terminals across machines"`

---

### Task 7: Hub, `aitl-dev` and owner checks

**Files:**
- Modify: `src/hub.rs` (`SourcesConfig { herdr_enabled, herdr_app_enabled, herdr_app_machines: Machines, wsl_distros, endpoint }`, `set_herdr_app(enabled, machines)`), `crates/aitl-dev/src/main.rs` (`run --herdr-app [--this-computer]`)
- Modify: `docs/superpowers/spikes/README.md` ("Plan 3b checks")

- [ ] **Step 1: Failing test** `hub_starts_herdr_app_source_and_forwards_snapshot` (fake core). **Steps 2–4: implement → pass.**
- [ ] **Step 5 [Windows]: Owner check** — install hooks (`--wsl Ubuntu`), `aitl-dev run --herdr-app --wsl Ubuntu`. Expect: rows for WSL and Mac Claude terminals named by title (Mac ones prefixed "macbook · "); this session appears **once** (Herdr app owns it; its hook lines are dropped); a prompt in a Mac terminal shows Working → Done; `--this-computer` hides the Mac rows. Remove hooks after; settings byte-identical.
- [ ] **Step 6 [Mac]: Owner check** — `aitl-dev install-hooks`, `aitl-dev run --herdr-app`: Mac terminals appear once; WSL terminals appear with "wsl-ubuntu · " prefixes. Remove hooks after.
- [ ] **Step 7: Commit** — `git commit -m "feat(dev): Herdr app source in the hub and aitl-dev"`
