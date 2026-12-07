# Plan 3: Sources Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything that turns Claude Code hooks and Herdr into `aitl_core::Message`s on macOS, native Windows and Windows+WSL, plus the hook installer, delivered as a library and a headless `aitl-dev` CLI that runs sources → core and prints effects.

**Architecture:** A new crate `aitl-sources` with small modules, blocking I/O on std threads, and one `std::sync::mpsc::Sender<aitl_core::Message>` as the output of every source. Herdr logic is written once in Rust over a `HerdrTransport` trait; macOS uses a Unix socket, WSL uses a multiplexed stdio relay (a Python script shipped inside the binary, run with `wsl.exe`). All parsing, merging and supervision decisions are pure functions with tests; transports get integration tests against fake servers. Plan 4 embeds this crate in the Tauri app; until then `aitl-dev` is the end-to-end harness.

**Tech Stack:** Rust stable, `serde`/`serde_json`, `interprocess` 2 (local sockets: Unix socket / Windows named pipe), `base64` 0.22, `aitl-core`. Python 3 stdlib (relay, inside WSL only).

**Spec:** `docs/superpowers/specs/2026-12-06-cross-platform-app-design.md` (§5.2 Sources, §5.4 hook installer). **Spike findings (binding where they differ from the spec):** `docs/superpowers/spikes/README.md` and `wsl-relay.md`.

## Global Constraints

- Hooks fail open: the hook helper exits 0 always; connect timeout **300 ms**; it never retries.
- Hook set (spec §5.2): UserPromptSubmit→working, PostToolUse `*`→working, Notification `permission_prompt`→blocked, Stop and StopFailure→done, SessionEnd→end. No `idle_prompt`. Hook timeout 10 s.
- Every hook command the app writes carries the marker argument **`--aitl-v1`**; the installer identifies its own hooks only by that token.
- Identifier `aitl`: Unix socket `~/Library/Application Support/io.github.brunogfranca.aitl/hook.sock` (macOS), named pipe `aitl-hook` (Windows), WSL relay socket `~/.cache/aitl/hook.sock`, WSL hook script `~/.config/aitl/hook`, relay lock `~/.cache/aitl/relay.lock`.
- **Never boot WSL:** nothing touches a distro (no `wsl.exe -d`, no `\\wsl$` path) unless `WSL_UTF8=1 wsl.exe -l --running --quiet` lists it in the latest poll. `docker-desktop*` distros are always ignored.
- Herdr: request `{"id","method","params"}` newline JSON; snapshot `agent.list`; `events.subscribe` with global `pane.created`, `pane.closed`, `pane.agent_detected` plus one `pane.agent_status_changed` subscription **per pane** (pane id required). Socket `$HERDR_SOCKET_PATH` or `~/.config/herdr/herdr.sock`.
- Owner decision: keep Herdr's semantics (watched finish → `idle`, no green). Turning Herdr off sends `Message::HerdrDisconnected` (Plan 2 ruling).
- settings.json: merge, never overwrite; back up to `settings.json.bak-aitl` before the first write; refuse (no change) if it doesn't parse.
- Code is read by an owner new to Rust: plain structs/enums, `match`, threads + channels; no async runtime, no macros beyond derives.

## Review Focus

- The app isn't running when a hook fires: the hook helper must return within ~300 ms with exit 0 and print nothing. Test in Task 2.
- `settings.json` that is missing, empty, has comments/trailing commas, or isn't an object: missing/empty → create; unparsable → refuse with an error, file untouched. Test in Task 8.
- Herdr not running or restarting: no error spam, backoff up to 30 s, `HerdrDisconnected` on loss, fresh snapshot on reconnect. Test in Task 5.
- Garbage on any line-based channel (invalid JSON, a 1 MB line, unknown `op`): ignored and logged once, never a panic, never a stuck reader. Test in Tasks 3 and 6.
- Distro names with spaces or non-ASCII letters: passed to `wsl.exe` as a separate argument (never through a shell string) and matched exactly. Test in Task 7.

---

### Task 1: Crate and wire format

**Files:**
- Modify: `Cargo.toml` (workspace members add `crates/aitl-sources`)
- Create: `crates/aitl-sources/Cargo.toml`, `src/lib.rs`, `src/wire.rs`

**Interfaces:**
- Consumes: `aitl_core::{HookEvent, HookKind, Status, Message}`
- Produces (`wire.rs`):
  - `#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)] pub struct HookLine { pub v: u8, pub state: HookState, pub session_id: String, pub cwd: String, pub herdr_pane: Option<String> }` (`v` = 1)
  - `#[serde(rename_all = "lowercase")] pub enum HookState { Working, Blocked, Done, End }` with `FromStr` (`"working"`…)
  - `pub fn encode(line: &HookLine) -> String` (single line, no trailing newline)
  - `pub fn decode(s: &str) -> Option<HookLine>` (`None` for invalid JSON, wrong `v`, or > 64 KiB)
  - `impl From<HookLine> for aitl_core::Message`: project = last path component of `cwd` (empty if none); `End` → `HookKind::End`

- [ ] **Step 1: Write failing tests in `wire.rs`**

```rust
#[test] fn round_trip() // encode then decode == original
#[test] fn decode_rejects_garbage_wrong_version_and_huge_lines() // "{", v:2, 70_000-char line -> None
#[test] fn into_message_uses_cwd_basename() // cwd "/home/b/dev/ibe-back" -> HookEvent.project == "ibe-back"
#[test] fn windows_cwd_basename() // cwd "C:\\Users\\b\\dev\\ajenda" -> "ajenda"
#[test] fn end_state_maps_to_hook_end()
```

- [ ] **Step 2: Run, see them fail** — `cargo test -p aitl-sources wire` → compile errors.
- [ ] **Step 3: Implement `wire.rs` as specified.** Basename: split on both `/` and `\`, take the last non-empty piece.
- [ ] **Step 4: Run, see them pass** — 5 passed.
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): crate and hook wire format"`

---

### Task 2: Hook helper

**Files:**
- Create: `crates/aitl-sources/src/hook.rs`, `crates/aitl-sources/src/bin/aitl-hook.rs`

**Interfaces:**
- Consumes: Task 1 `HookLine`, `HookState`, `encode`
- Produces:
  - `pub fn build_line(state: HookState, stdin_json: &str, herdr_pane: Option<String>) -> HookLine` — `session_id` and `cwd` from Claude's stdin JSON (`session_id`, `cwd`); missing/invalid → empty strings
  - `pub fn send(endpoint: &Endpoint, line: &str, timeout: Duration) -> bool` — connect + write one line + newline; false on any error
  - `pub enum Endpoint { UnixPath(PathBuf), WindowsPipe(String) }` with `pub fn default_endpoint() -> Endpoint` (per Global Constraints)
  - Binary `aitl-hook <state> [--aitl-v1] [--endpoint <path-or-pipe>]`: reads all stdin, reads `HERDR_PANE_ID` from env, sends, **always exits 0, prints nothing**

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn build_line_reads_session_and_cwd() // stdin {"session_id":"s1","cwd":"/x/proj","hook_event_name":"Stop"}
#[test] fn build_line_tolerates_garbage_stdin() // "not json" -> session_id "" , cwd ""
#[cfg(unix)] #[test] fn send_delivers_one_line_to_unix_socket() // temp dir listener receives encode(..)+"\n"
#[test] fn send_returns_false_fast_when_nobody_listens() // nonexistent endpoint; elapsed < 400 ms
```
and `tests/hook_bin.rs`:
```rust
#[test] fn binary_exits_zero_silently_without_app() // run aitl-hook done --aitl-v1 --endpoint <missing>; status 0, stdout+stderr empty, < 1 s
```

- [ ] **Step 2: Run, see them fail** — `cargo test -p aitl-sources hook` and `--test hook_bin`.
- [ ] **Step 3: Implement `hook.rs` and the binary** using `interprocess::local_socket` (`GenericFilePath` for Unix, `GenericNamespaced` for the Windows pipe); apply the timeout to connect and write.
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5 [Windows]: Run the same tests on Windows** — `cargo test -p aitl-sources` in the spikes-style Windows worktree; expected: all pass (named pipe path for `send_returns_false_fast…`).
- [ ] **Step 6: Commit** — `git commit -m "feat(sources): hook helper library and aitl-hook binary"`

---

### Task 3: Hook listener

**Files:**
- Create: `crates/aitl-sources/src/listener.rs`

**Interfaces:**
- Consumes: Task 1 `decode`, Task 2 `Endpoint`
- Produces:
  - `pub fn spawn_listener(endpoint: Endpoint, out: Sender<aitl_core::Message>) -> std::io::Result<ListenerHandle>` — accepts connections on a thread; one thread per connection reads lines (max 64 KiB per line, longer lines are dropped up to the next newline), decodes, sends `Message::Hook`; invalid lines are counted and skipped
  - `pub struct ListenerHandle { pub bad_lines: Arc<AtomicU64> }` with `fn stop(self)`
  - On Unix, removes a stale socket file before binding.

- [ ] **Step 1: Write failing tests** (`tests/listener.rs`, Unix-gated where using paths)

```rust
#[test] fn hook_line_becomes_message()
#[test] fn burst_of_50_concurrent_senders_all_arrive() // 50 threads send(); 50 messages received within 2 s
#[test] fn garbage_and_oversized_lines_are_skipped_without_blocking() // "{", 1 MB line, then a valid line -> exactly 1 message, bad_lines == 2
#[test] fn stale_socket_file_is_replaced()
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement `listener.rs`.** Read with `BufRead::read_until(b'\n')` into a buffer capped at 64 KiB; on overflow discard until newline.
- [ ] **Step 4: Run, see them pass; Step 5 [Windows]: rerun on Windows (named pipe).**
- [ ] **Step 6: Commit** — `git commit -m "feat(sources): hook listener"`

---

### Task 4: Herdr protocol and session logic

**Files:**
- Create: `crates/aitl-sources/src/herdr/mod.rs`, `herdr/protocol.rs`, `herdr/session.rs`
- Create: `crates/aitl-sources/tests/fixtures/herdr/` with lines captured in the spike (`agent_list.json`, `status_working.json`, `status_done.json`, `subscription_started.json`)

**Interfaces:**
- Consumes: `aitl_core::{HerdrPane, HerdrStatus, Message}`
- Produces:
  - `protocol.rs`: `pub fn request(id: &str, method: &str, params: serde_json::Value) -> String`; `pub fn subscribe_global(id) -> String`; `pub fn subscribe_pane(id, pane_id) -> String`; `pub fn parse(line: &str) -> Option<Incoming>` with `pub enum Incoming { AgentList(Vec<HerdrPane>), StatusChanged { pane_id: String, agent: Option<String>, status: HerdrStatus }, PaneCreated(String), PaneClosed(String), AgentDetected { pane_id: String, agent: Option<String> }, SubscriptionStarted, Other }`
  - Pane name for `HerdrPane.name`: `name`, else `terminal_title_stripped`, else the last component of `cwd`, else the pane id.
  - `session.rs`: `pub trait HerdrTransport { fn open(&mut self) -> std::io::Result<Conn>; }`, `pub struct Conn { pub tx: Sender<String>, pub rx: Receiver<String> }`, and `pub fn run_session(t: &mut dyn HerdrTransport, out: &Sender<Message>, stop: &AtomicBool) -> SessionEnd` — opens conn A: `agent.list` → `HerdrSnapshot`; then global subscription; one extra conn per agent pane for its status subscription; `AgentDetected`/`PaneCreated` with an agent → new per-pane conn; `PaneClosed` → `HerdrEvent` with `agent: None` (ends the session in core) and drop that conn; returns when conn A closes (`SessionEnd::Lost`) or `stop` is set.

- [ ] **Step 1: Write failing tests** (`tests/herdr_protocol.rs`, `tests/herdr_session.rs` with a `FakeTransport` that scripts replies per opened conn)

```rust
#[test] fn parses_agent_list_fixture() // pane "w5:p1", agent claude, status Idle, name fallback works
#[test] fn parses_status_changed_fixture()
#[test] fn unknown_and_garbage_lines_are_other_or_none()
#[test] fn session_sends_snapshot_then_status_events()
#[test] fn session_subscribes_per_pane_including_late_panes() // AgentDetected for w5:p2 -> a new conn sends subscribe_pane("w5:p2")
#[test] fn pane_closed_ends_that_pane()
#[test] fn session_returns_lost_when_main_conn_closes()
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement `protocol.rs` and `session.rs`.**
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): Herdr protocol and session logic"`

---

### Task 5: Herdr direct transport and supervisor (macOS / Linux)

**Files:**
- Create: `crates/aitl-sources/src/herdr/unix.rs`, `herdr/supervisor.rs`

**Interfaces:**
- Consumes: Task 4 `HerdrTransport`, `run_session`
- Produces:
  - `#[cfg(unix)] pub struct UnixTransport { pub path: PathBuf }` implementing `HerdrTransport` (one `UnixStream` per `open`, reader and writer threads)
  - `pub fn socket_path() -> PathBuf` (`$HERDR_SOCKET_PATH` or `~/.config/herdr/herdr.sock`)
  - `pub fn supervise(make: impl FnMut() -> Box<dyn HerdrTransport>, out: Sender<Message>, stop: Arc<AtomicBool>, sleep: impl Fn(Duration))` — loop: run a session; on loss send `HerdrDisconnected` once; back off 1, 2, 4 … 30 s while the socket is missing; reset backoff after a session that lasted ≥ 30 s
  - `pub fn backoff(attempt: u32) -> Duration` (pure)

- [ ] **Step 1: Write failing tests** (`tests/herdr_unix.rs`, unix-gated; a fake Herdr server on a temp Unix socket replying from fixtures)

```rust
#[test] fn backoff_doubles_to_thirty_seconds() // 1,2,4,8,16,30,30
#[test] fn connects_and_streams_from_fake_server()
#[test] fn server_restart_sends_disconnected_then_new_snapshot()
#[test] fn missing_socket_backs_off_without_spamming() // 3 attempts recorded with injected sleep; exactly 0 Disconnected messages before any successful session
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement `unix.rs` and `supervisor.rs`** (inject `sleep` so tests don't wait).
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): Herdr Unix transport and reconnect supervisor"`

---

### Task 6: WSL relay (multiplexed stdio)

**Files:**
- Create: `crates/aitl-sources/src/wsl/relay.py` (embedded with `include_str!`), `src/wsl/mux.rs`

**Interfaces:**
- Relay protocol (one JSON object per line, both directions):
  - host → relay: `{"op":"open","c":N}` (open a Herdr connection), `{"op":"line","c":N,"data":"<herdr line>"}`, `{"op":"close","c":N}`
  - relay → host: `{"op":"hello","v":1}`, `{"op":"opened","c":N}`, `{"op":"open_failed","c":N,"error":"..."}`, `{"op":"line","c":N,"data":"..."}`, `{"op":"closed","c":N}`, `{"op":"hook","data":"<hook line>"}`, `{"op":"log","msg":"..."}`
- Relay rules: takes `flock` on `~/.cache/aitl/relay.lock` (if held → `{"op":"log","msg":"relay already running"}` then exit 3); binds `~/.cache/aitl/hook.sock` only after the lock; **exits when stdin closes** (host gone); lines > 64 KiB dropped.
- Produces (`mux.rs`):
  - `pub fn launcher_args(distro: &str) -> Vec<String>` → `["-d", distro, "-e", "python3", "-u", "-c", "import base64;exec(base64.b64decode('<b64>'))"]`
  - `pub struct MuxTransport` implementing `HerdrTransport` over a child's stdin/stdout, plus `pub fn hooks(&self) -> Receiver<String>` for hook lines
  - `pub fn spawn_relay(cmd: Command) -> std::io::Result<(MuxTransport, Child)>` (the caller passes `wsl.exe` + `launcher_args`, or in tests `python3 relay.py`)

- [ ] **Step 1: Write failing tests** (`tests/wsl_relay.rs`, unix-gated: run `python3 src/wsl/relay.py` directly with `HOME` set to a temp dir and `HERDR_SOCKET_PATH` pointing at the Task 5 fake server)

```rust
#[test] fn relay_says_hello_and_forwards_hook_lines()
#[test] fn relay_proxies_two_herdr_connections_independently()
#[test] fn relay_exits_when_stdin_closes() // child exits within 2 s, no orphan
#[test] fn second_relay_refuses_while_first_holds_lock() // exit code 3, first still receives hooks
#[test] fn garbage_from_host_is_ignored()
#[test] fn launcher_args_keep_distro_as_one_argument() // distro "My Distro ü" stays one element
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement `relay.py` (stdlib only) and `mux.rs`.**
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5 [Windows]: Smoke test through `wsl.exe`** — `cargo run -p aitl-sources --example relay_smoke -- Ubuntu` (create `examples/relay_smoke.rs`: spawns the real relay via `wsl.exe`, prints ops for 20 s). Owner fires `echo '{"session_id":"x","cwd":"/tmp"}' | ~/.config/aitl/hook done` after Task 8 installs it, or uses a manual `nc -U`. Expected: `hello`, then a `hook` op.
- [ ] **Step 6: Commit** — `git commit -m "feat(sources): WSL relay with multiplexed Herdr connections"`

---

### Task 7: WSL discovery and relay supervisor

**Files:**
- Create: `crates/aitl-sources/src/wsl/distros.rs`, `src/wsl/supervisor.rs`

**Interfaces:**
- Produces:
  - `pub fn parse_running(stdout: &str) -> Vec<String>` — trims, drops empty lines and names starting `docker-desktop`, strips a UTF-8 BOM
  - `pub fn list_running() -> std::io::Result<Vec<String>>` (Windows only: `wsl.exe -l --running --quiet` with env `WSL_UTF8=1`)
  - `pub struct RelayPlan { pub start: Vec<String>, pub stop: Vec<String> }` and `pub fn plan(selected: &[String], running: &[String], active: &[String]) -> RelayPlan` (pure: start = selected ∩ running − active; stop = active − (selected ∩ running))
  - `pub fn supervise_wsl(selected: Arc<Mutex<Vec<String>>>, out: Sender<Message>, stop: Arc<AtomicBool>)` (Windows only): every 30 s `list_running` → `plan` → start/stop relays; per relay, a thread forwarding hook lines (Task 1 `decode` → `Message`) and a Herdr `supervise` using `MuxTransport`; relay exit → backoff restart (1…30 s) but only while the distro is still running

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn parse_running_filters_docker_and_blank_lines() // "Ubuntu\r\ndocker-desktop\r\n\r\n" -> ["Ubuntu"]
#[test] fn parse_running_keeps_names_with_spaces_and_unicode() // "My Distro ü" survives intact
#[test] fn plan_never_starts_a_stopped_distro() // selected [A,B], running [A] -> start [A] only
#[test] fn plan_stops_relays_for_distros_that_stopped_or_were_deselected()
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** `list_running` and `supervise_wsl` are `#[cfg(windows)]`; the pure parts compile everywhere.
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): WSL discovery and relay supervisor"`

---

### Task 8: Hook installer

**Files:**
- Create: `crates/aitl-sources/src/installer/mod.rs`, `installer/merge.rs`, `installer/locations.rs`, `installer/wsl_hook.sh` (embedded)

**Interfaces:**
- Produces:
  - `merge.rs` (pure, `serde_json::Value`):
    - `pub fn desired_hooks(command_for: impl Fn(HookState) -> String) -> Value` — the hook table from Global Constraints; every command contains `--aitl-v1`
    - `pub fn status(settings: &Value) -> HookStatus` with `pub enum HookStatus { Installed, NotInstalled, NeedsRepair }` (repair = some but not all of our hooks, or a stale command string)
    - `pub fn install(settings: Value, desired: &Value) -> Value` — removes our existing entries (marker), appends desired ones, keeps every other key and hook untouched
    - `pub fn remove(settings: Value) -> Value` — drops entries whose command contains `--aitl-v1`; drops matcher groups left empty; drops `hooks` if empty
  - `locations.rs`:
    - `pub enum Location { Native(PathBuf), Wsl { distro: String, home_unc: PathBuf } }`
    - `pub fn native() -> Location` (`~/.claude/settings.json` on macOS, `%USERPROFILE%\.claude\settings.json` on Windows)
    - `pub fn wsl(distro: &str, running: &[String]) -> Option<Location>` — `None` unless `distro` is in `running`; home from `wsl.exe -d <distro> -e printenv HOME`, path `\\wsl.localhost\<distro>\<home>\.claude\settings.json`
  - `mod.rs`: `pub fn apply(loc: &Location, action: Action) -> Result<HookStatus, InstallError>` with `pub enum Action { Install, Remove, Check }`: read file (missing/empty → `{}`), parse (fail → `InstallError::Unparsable`, no write), back up once to `settings.json.bak-aitl`, write atomically (temp file + rename); for `Wsl` + `Install`, also write `~/.config/aitl/hook` (from `wsl_hook.sh`, mode 755) through the same UNC path
  - Commands: native `"<path to aitl-hook>" <state> --aitl-v1` (path passed by the caller); WSL `~/.config/aitl/hook <state> --aitl-v1`

- [ ] **Step 1: Write failing tests** (`tests/installer.rs`, temp dirs; `Location::Native` only)

```rust
#[test] fn install_into_missing_file_creates_it()
#[test] fn install_keeps_other_hooks_and_keys() // Herdr SessionStart hook, statusLine, plugins untouched
#[test] fn install_twice_is_idempotent()
#[test] fn remove_drops_only_marked_hooks_and_empty_groups()
#[test] fn status_detects_partial_install_as_needs_repair()
#[test] fn unparsable_file_is_refused_and_untouched() // "{ // comment\n}" -> Err(Unparsable), bytes identical
#[test] fn backup_written_once_before_first_change()
#[test] fn wsl_location_refuses_stopped_distro() // wsl("Ubuntu", &[]) -> None, no process spawned
```

- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** `wsl_hook.sh`: Task 2's behaviour in POSIX sh + `python3` (fallback `nc -U -q0`), reading `HERDR_PANE_ID`, sending a Task 1 `HookLine` to `~/.cache/aitl/hook.sock`, 0.3 s timeout, `exit 0`.
- [ ] **Step 4: Run, see them pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(sources): hook installer with marker-based merge, repair and removal"`

---

### Task 9: `aitl-dev` headless harness and owner checks

**Files:**
- Create: `crates/aitl-sources/src/hub.rs`, `crates/aitl-dev/` (bin crate; add to workspace)

**Interfaces:**
- Produces:
  - `hub.rs`: `pub struct SourcesConfig { pub herdr_enabled: bool, pub wsl_distros: Vec<String> }` and `pub fn start(cfg: SourcesConfig, out: Sender<Message>) -> Hub` — starts the native listener, Herdr (`supervise` with `UnixTransport` on macOS), and on Windows `supervise_wsl`; `Hub::set_herdr_enabled(false)` stops Herdr and sends `HerdrDisconnected`
  - `aitl-dev` commands: `install-hooks [--wsl <distro>]`, `remove-hooks [--wsl <distro>]`, `run [--herdr] [--wsl <distro>]…` (runs hub → `Core` → prints each `Effect` as one line, ticking on `WakeAt`)

- [ ] **Step 1: Write a failing test** `tests/hub.rs`: `hub_forwards_listener_messages_to_core_channel` (Unix endpoint in a temp dir via `SourcesConfig` override).
- [ ] **Step 2–4: Run → implement `hub.rs` and `aitl-dev` → pass.**
- [ ] **Step 5 [Windows]: Owner end-to-end** — `aitl-dev install-hooks` (native) and `aitl-dev install-hooks --wsl Ubuntu`, then `aitl-dev run --herdr --wsl Ubuntu`. Check: a native Windows Claude session prints Tray/Light effects; a WSL Claude session (plain terminal) prints effects; Claude inside a Herdr pane appears once, through Herdr; `wsl --shutdown` **from a Windows terminal** while `run` is active stops that relay cleanly, and it reattaches when you reopen WSL; the app never starts WSL by itself (run with WSL shut down: nothing boots). Then `aitl-dev remove-hooks` for both and confirm settings are back to the original (diff against the backup). Expected: all items behave as described; record results in `docs/superpowers/spikes/README.md` under "Plan 3 checks". Disable the old vibesignal hooks first and restore them after, as in Plan 1.
- [ ] **Step 6 [Mac]: Owner end-to-end** — same with native hooks and `--herdr`.
- [ ] **Step 7: Commit** — `git commit -m "feat(dev): aitl-dev harness wiring sources to the core"`
