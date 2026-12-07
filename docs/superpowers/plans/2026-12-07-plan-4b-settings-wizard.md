# Plan 4b: Settings and Setup Wizard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Saved settings applied live, a Settings window (General / Sources / Light) and a first-run setup wizard, so a regular user never edits a file or runs a command.

**Architecture:** A `settings` module owns a versioned `Settings` struct saved as JSON in the app's config dir (atomic writes). A `Controller` applies a new `Settings` to the running pieces: engine (`Message::SetConfig`), sources hub (`set_herdr_enabled`, `set_herdr_app`, `set_wsl_distros`) and tray (left-click action). Hook management reuses `aitl_sources::installer` with the app binary as the hook command. The Settings window and the wizard are static HTML/JS pages like the popover: pure `render…`/step functions tested with Node, thin glue calling Tauri commands.

**Tech Stack:** as Plan 4a (Rust, Tauri 2, static HTML/CSS/JS, Node for UI tests).

**Spec:** `docs/superpowers/specs/2026-12-06-cross-platform-app-design.md` §6 (wizard), §7 (settings; mockups at https://claude.ai/artifact/6SeGUsiGuWHS1yJh9GJ1DX#settings); addendum `2026-12-07-herdr-app-source-design.md` (Herdr app setting, seen-as-dismissed); `docs/superpowers/spikes/README.md` (Herdr desktop app vs CLI findings).

## Global Constraints

- Settings file: `<app config dir>/settings.json` (Tauri `app_config_dir()`: `%APPDATA%\io.github.brunogfranca.aitl\` on Windows, `~/Library/Application Support/io.github.brunogfranca.aitl/` on macOS). Field `"version": 1`. Unknown fields ignored, missing fields take defaults (serde `default`). Written atomically (temp + rename). An unreadable file is renamed to `settings.json.broken` and defaults are used (never crash).
- Settings fields and defaults: `left_click` = `ShowSessions` (`ShowSessions | DismissAll`); `start_at_login` = true and `auto_update` = true (stored now, applied in Plan 5; their controls say "Applies once installed" until then); `sources.herdr_app` (detected), `sources.herdr_app_machines` = `All` (`All | ThisComputer`), `sources.herdr_cli` (detected), `sources.wsl_distros` (running distros except `docker-desktop*`); `light` = `aitl_core::LightConfig::default()` (max 100, dimmed 15, Needs you/Done `BlinkThenDim`, Working `Dim`); `wizard_done` = false.
- Hook commands: native `"<app exe>" hook <state> --aitl-v1` (path with forward slashes, quoted only if it has spaces); WSL `~/.config/aitl/hook <state> --aitl-v1`. WSL locations are only touched for **running** distros (never boot WSL); stopped selected distros show "Not running" with no buttons.
- Copy (exact):
  - Herdr app: "Herdr app" toggle; "Show Herdr sessions from" select: "All my Herdr machines" / "This computer only"; note: "Works only for sessions running in the Herdr app. Sessions on other machines that aren't in the Herdr app aren't included."
  - Herdr CLI: "Herdr (command-line workspace)".
  - Clicking the icon: "Show sessions" / "Dismiss all"; note "Right-click always opens the menu".
  - Light modes: "Blink, then dim" / "Blink, then off" / "Dim" / "Off"; sliders "Max brightness", "Dimmed brightness" ("where the light settles"); note "Blinks go from max brightness down to 15%, three times. These settings change only the light, not the tray."; no light: "No light connected. Plug in a Luxafor to use it." with controls disabled.
  - Hook status: "Installed" / "Not installed" / "Needs repair" / "Not running"; buttons "Install" / "Repair" / "Remove".
- Wizard steps (spec §6, adapted to the Herdr desktop app finding): Welcome → Herdr (app and/or CLI detected and pre-selected; one line: "Claude Code hooks stay installed as a backup for sessions outside Herdr.") → Claude Code (locations with checkboxes; "Nothing else in your settings changes.") → WSL checks (Windows, only if a distro is selected: `python3` present; plain fix "Install Python 3 in <distro>: sudo apt install python3") → Light (plug in, Test, Skip) → Windows only: pin the icon (Settings → Personalization → Taskbar → Other system tray icons) → Done ("Look for the dot in your tray / menu bar").
- The wizard opens on first run (no settings file, or `wizard_done` false); Settings… in the menu and the popover gear open Settings. Closing the wizard early saves what was chosen and marks `wizard_done` true.
- Only one place writes settings (`settings::save`), only one applies them (`Controller::apply`).

## Review Focus

- A settings file from a newer version (extra fields) or partially missing fields: loads with defaults for missing ones, keeps working, and saving doesn't drop the unknown fields' effect on this version. Test in Task 1.
- A corrupt settings file (truncated JSON): app starts with defaults, file kept as `.broken`. Test in Task 1.
- Turning a source off and on again quickly (toggle twice): ends in the requested state, no duplicate relays or sessions. Test in Task 2.
- Installing hooks into a WSL distro that stopped since the Sources pane opened: refused with "Not running", nothing written, WSL not booted. Test in Task 3.
- Changing light settings mid-blink: the blink continues with the new max level and the settled colour uses the new dimmed level (core rule), visible in the light immediately. Test in Task 2.

---

### Task 1: Settings model and store

**Files:**
- Create: `app/src-tauri/src/settings.rs`; Test: unit tests in `settings.rs`

**Interfaces:**
- `#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)] pub struct Settings { version: u32, left_click: LeftClick, start_at_login: bool, auto_update: bool, sources: SourceSettings, light: aitl_core::LightConfig, wizard_done: bool }` (all with serde defaults per Global Constraints)
- `pub struct SourceSettings { herdr_app: bool, herdr_app_machines: aitl_sources::hub::Machines, herdr_cli: bool, wsl_distros: Vec<String> }` (`Machines` gains `Serialize/Deserialize`)
- `pub fn defaults_from(detected: &aitl_sources::hub::SourcesConfig) -> Settings`
- `pub fn load(path: &Path, detected: &SourcesConfig) -> (Settings, LoadOutcome)` with `pub enum LoadOutcome { Missing, Loaded, Recovered /* was broken; renamed */ }`
- `pub fn save(path: &Path, s: &Settings) -> std::io::Result<()>` (atomic)
- `pub fn to_sources(s: &Settings) -> SourcesConfig` and `pub fn to_core(s: &Settings) -> aitl_core::Config`

- [ ] **Step 1: Failing tests:** `missing_file_gives_detected_defaults` (Missing), `round_trip_save_load`, `unknown_fields_are_ignored_and_missing_fields_default` (Review Focus), `corrupt_file_is_renamed_and_defaults_used` (Recovered; `.broken` exists), `save_is_atomic` (no `.tmp` left; contents complete), `to_core_and_to_sources_map_fields`.
- [ ] **Step 2: Run → fail. Step 3: Implement. Step 4: Run → pass** (`cargo test -p aitl-app settings` on Windows).
- [ ] **Step 5: Commit** — `git commit -m "feat(app): settings model and store"`

---

### Task 2: Applying settings live

**Files:**
- Create: `app/src-tauri/src/controller.rs`; Modify: `main.rs` (load settings at start instead of `defaults::detect()` alone; `Controller` in Tauri state), `tray.rs` (left-click reads the current `LeftClick`), `crates/aitl-sources/src/hub.rs` (`Machines` serde derive); Test: unit tests in `controller.rs` with fakes

**Interfaces:**
- `pub trait Targets: Send { fn core(&mut self, c: aitl_core::Config); fn herdr(&mut self, on: bool); fn herdr_app(&mut self, on: bool, m: Machines); fn wsl(&mut self, distros: Vec<String>); fn left_click(&mut self, l: LeftClick); }` (real impl: engine `Input::Core(Message::SetConfig)`, `Hub` setters, an `Arc<Mutex<LeftClick>>` the tray reads)
- `pub struct Controller<T: Targets> { current: Settings, targets: T, path: PathBuf }` with `pub fn apply(&mut self, new: Settings) -> std::io::Result<()>` — saves, then calls only the targets whose part changed (diff by field)
- Tauri commands: `get_settings() -> Settings`, `set_settings(s: Settings) -> Result<(), String>`

- [ ] **Step 1: Failing tests:** `apply_calls_only_changed_targets`, `toggling_a_source_twice_ends_in_requested_state` (Review Focus), `light_change_reaches_core_config`, `apply_saves_before_applying` (file reflects new settings), `left_click_setting_is_shared_with_tray`.
- [ ] **Step 2: Run → fail. Step 3: Implement**, then a core-level test in `crates/aitl-core/tests/config.rs`: `changing_max_brightness_mid_blink_uses_new_level` (Review Focus; the core already supports it — this pins it). **Step 4: Run → pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(app): apply settings live"`

---

### Task 3: Hook management

**Files:**
- Create: `app/src-tauri/src/hooks.rs`; Test: unit tests in `hooks.rs` (temp dirs, `Location::Native` only; WSL via an injected "running distros" list)

**Interfaces:**
- `pub struct HookRow { pub id: String /* "native" | "wsl:<distro>" */, pub label: String /* "Windows" | "macOS" | "WSL: Ubuntu" */, pub status: RowStatus }` with `pub enum RowStatus { Installed, NotInstalled, NeedsRepair, NotRunning, Error(String) }`
- `pub fn rows(selected_wsl: &[String], running: &[String]) -> Vec<HookRow>` (native first; WSL rows for selected distros, `NotRunning` if not in `running`, never touching them)
- `pub fn act(id: &str, action: Action, running: &[String]) -> HookRow` — refuses `NotRunning` without writing (Review Focus)
- `pub fn native_command(exe: &Path, s: HookState) -> String` (forward slashes; quoted only with spaces)
- Tauri commands: `hook_rows()`, `hook_action(id, action)`

- [ ] **Step 1: Failing tests:** `native_command_uses_app_binary_hook_mode`, `paths_with_spaces_are_quoted`, `rows_list_native_then_selected_wsl`, `stopped_distro_is_not_running_and_untouched`, `install_then_check_reports_installed` (native, temp HOME via injected path), `remove_reports_not_installed`.
- [ ] **Step 2–4: Run → fail → implement → pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(app): Claude Code hook management"`

---

### Task 4: Settings window

**Files:**
- Create: `app/ui/settings.html`, `app/ui/settings.css`, `app/ui/settings.js`, `app/ui/settings-view.js`; Test: `app/ui/settings.test.mjs`
- Modify: `tauri.conf.json` (window `settings`: 860×560, decorated, hidden, centred), `capabilities/default.json` (add `settings`), `tray.rs` (enable "Settings…"), `app/ui/view.js` + `popover.js` (gear button opens Settings), `main.rs` (`open_settings` command)

**Interfaces:**
- JS pure functions in `settings-view.js`: `renderGeneral(s)`, `renderSources(s, hookRows, status)`, `renderLight(s, lightStatus)` returning HTML strings (escaped); `readForm(doc, s)` → updated settings object
- Layout per the approved mockup: sidebar General / Sources / Light; copy per Global Constraints; controls disabled with "Applies once installed" for start-at-login/auto-update; version from `get_version` command

- [ ] **Step 1: Failing JS tests:** `general_shows_left_click_choice`, `sources_shows_herdr_app_machines_note`, `sources_rows_show_status_and_buttons` (Installed→Remove, NotInstalled→Install, NeedsRepair→Repair, NotRunning→no button), `light_disabled_without_device`, `light_modes_and_sliders_reflect_settings`, `escapes_distro_names`.
- [ ] **Step 2–4: Run → fail → implement → pass** (`node app/ui/settings.test.mjs`).
- [ ] **Step 5: Wire the window**: open from the menu and the gear; changes call `set_settings` immediately (no Save button); hook buttons call `hook_action` and re-render the row.
- [ ] **Step 6: Commit** — `git commit -m "feat(app): Settings window"`

---

### Task 5: Light test

**Files:**
- Modify: `app/src-tauri/src/light/device.rs` (accept a `LightCommand::{Set(Option<[u8;3]>), Test}`), `engine.rs`/`main.rs` (route), Settings Light pane "Test" button; Test: unit test in `luxafor.rs`

**Interfaces:**
- `pub enum LightCommand { Set(Option<[u8; 3]>), Test }`; `Test` plays red → green → yellow (1 s each, at max brightness) then restores the latest `Set` colour
- Tauri command `test_light()`

- [ ] **Step 1: Failing test:** `test_sequence_restores_latest_colour` (fake device: writes red, green, yellow, then the previous colour).
- [ ] **Step 2–4: Run → fail → implement → pass.**
- [ ] **Step 5: Commit** — `git commit -m "feat(app): light test"`

---

### Task 6: Setup wizard

**Files:**
- Create: `app/ui/wizard.html`, `app/ui/wizard.css`, `app/ui/wizard.js`, `app/ui/wizard-steps.js`; Test: `app/ui/wizard.test.mjs`; Create: `app/src-tauri/src/detect.rs` (commands `detect()` → `{ os, herdr_app, herdr_cli, wsl: [{ name, running, python3 }] }`); Modify: `tauri.conf.json` (window `wizard`: 640×480, decorated, hidden, centred), `main.rs` (open wizard on first run)

**Interfaces:**
- JS `steps(env)` → ordered step ids for this machine (`welcome`, `herdr`, `claude`, `wsl` only on Windows with a selected distro, `light`, `pin` only on Windows, `done`); `renderStep(id, state, env)` → HTML; `nextState(state, input)` → state (pure)
- Rust `detect.rs`: `python3_in(distro)` runs `wsl.exe -d <distro> -e python3 --version` **only for running distros**
- Finishing (or closing early): `set_settings({...chosen, wizard_done: true})`, then `hook_action("install")` for each checked location

- [ ] **Step 1: Failing JS tests:** `mac_has_no_wsl_or_pin_steps`, `windows_with_distro_has_wsl_and_pin_steps`, `herdr_step_preselects_detected`, `claude_step_lists_locations_checked_by_default`, `wsl_step_shows_python_fix_when_missing`, `closing_early_marks_wizard_done`.
- [ ] **Step 2–4: Run → fail → implement → pass.**
- [ ] **Step 5: Rust unit test** `detect_never_probes_stopped_distros` (inject the running list; assert no probe for stopped ones).
- [ ] **Step 6: Commit** — `git commit -m "feat(app): first-run setup wizard"`

---

### Task 7: Owner checks

- [ ] **Step 1 [Windows]:** move the current settings file aside if any (first run), run the release build: the wizard appears; walk through it (Herdr app pre-selected; WSL Ubuntu with python3 ✓; hooks installed; light test; pin instructions). Then Settings: switch "This computer only" (Mac rows vanish from the popover), turn the Herdr app off/on, change Done to "Blink, then off" and Max brightness to 60% (watch the light), left click → Dismiss all, Remove/Install hooks for WSL (settings.json changes and comes back byte-identical after remove+install of only our entries). Restart the app: settings persist; no wizard.
- [ ] **Step 2 [Mac]:** same on the Mac (no WSL/pin steps).
- [ ] **Step 3:** record results in `docs/superpowers/spikes/README.md` ("Plan 4b checks"); commit.
