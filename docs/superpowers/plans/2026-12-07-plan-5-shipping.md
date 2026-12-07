# Plan 5: Shipping (installers, updates, start at login, CI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Anyone can install AI Traffic Lights from a GitHub release on Windows or macOS; it starts at login, runs once, removes its hooks on uninstall and updates itself.

**Architecture:** Tauri plugins (single-instance, autostart, updater, process, opener) wired through the existing `Controller`/`Targets` seam so settings changes reach them; a small `updates` module holds the update state machine as pure functions; bundling via Tauri's NSIS (per-user) and DMG targets; GitHub Actions run tests on all three OSes and build signed releases with `tauri-action` on a version tag.

**Tech Stack:** Tauri 2 plugins, NSIS installer hooks, GitHub Actions (`tauri-apps/tauri-action@v0`), Python 3 for the release script.

**Spec:** `docs/superpowers/specs/2026-12-06-cross-platform-app-design.md` §2 (goals), §5.4 (platform services), §8 (delivery); deferred findings from the Plan 4b review (Herdr CLI in WSL, macOS App Translocation).

## Global Constraints

- Identifier fixed forever: short name `aitl`, bundle id `io.github.brunogfranca.aitl`.
- Windows: NSIS **per-user** installer (`installMode: "currentUser"`, no admin). Unsigned Windows betas are acceptable.
- macOS: signed (Developer ID) and notarized DMG, universal binary (`--target universal-apple-darwin`).
- Updates: `tauri-plugin-updater`, signed, from GitHub Releases `latest.json` on this repo; the release target repo is ONE setting in the release workflow.
- Release flow: bump version, tag `vX.Y.Z`, push. CI builds a **draft** release; the owner publishes it.
- Autostart on by default (`start_at_login: true`), toggle in Settings. A second launch opens the popover.
- Hooks always fail open. Uninstall removes our hook entries only (installer merge code), never other entries.
- Never start a WSL distro: only running distros are probed or changed.
- The repo is public: no keys, certificates or passwords in the repo; secrets live in GitHub Actions secrets and `~/.tauri/` on the owner's machine.

## Review Focus

- An update finishes downloading while a session needs you: the app must not restart under the user; it waits until all is quiet. Test `may_restart_only_when_all_quiet` (Task 4).
- No network / GitHub down / bad signature: status shows a plain error, nothing crashes, the next scheduled check retries. Test `check_error_is_reported_not_fatal` (Task 4).
- Uninstall while a WSL distro is stopped: that distro is left alone (its hook script fails open), the uninstaller never boots it. Test `remove_all_skips_stopped_distros` (Task 2).
- Hooks pointing at an old exe path after the app moved (Windows reinstall elsewhere, Mac moved out of Downloads): rows show Needs repair and the app offers it at start. Test `needs_attention_only_for_needs_repair` (Task 2).
- The app is moved or updated to a new path: start-at-login must point at the current exe. Test `startup_sync_reapplies_autostart` (Task 1).
- A user double-clicks the app while it is running: no second tray icon, the popover opens. Owner check (Task 7), plugin registered first (Task 1).

---

### Task 1: Start at login and single instance

**Files:** Modify `app/src-tauri/Cargo.toml`, `app/src-tauri/src/main.rs`, `app/src-tauri/src/controller.rs`, `app/src-tauri/capabilities/default.json`, `app/ui/settings-view.js`, `app/ui/settings.test.mjs`.

**Interfaces:**
- Produces: `Targets::autostart(&mut self, on: bool)`; `Controller::sync_platform(&mut self)` (calls `autostart(current.start_at_login)`).

- [ ] **Step 1: Failing tests** in `controller.rs`: `start_at_login_change_reaches_autostart` (apply with flipped `start_at_login` → fake records `autostart(false)`, unrelated changes don't call it), `startup_sync_reapplies_autostart` (`sync_platform()` → `autostart(true)` with defaults). In `settings.test.mjs`: update `switches_are_role_switch` so `start_at_login` is **not** disabled; its note reads "Opens AI Traffic Lights when you sign in".
- [ ] **Step 2: Run** `cargo.exe test -p aitl-app controller` and `node app/ui/settings.test.mjs` → FAIL.
- [ ] **Step 3: Implement.** Add `tauri-plugin-single-instance = "2"` (registered FIRST in the builder; callback shows the popover via `popover::toggle(app, None)` only if hidden) and `tauri-plugin-autostart = "2"` (`MacosLauncher::LaunchAgent`, no args). `AppTargets::autostart` calls `app.autolaunch().enable()/disable()`, ignoring errors (log only). Call `sync_platform()` once at setup. Capability: `autostart:default`. Settings view: `start_at_login` enabled with the new note.
- [ ] **Step 4: Run** both → PASS; `cargo.exe clippy -q -p aitl-app --all-targets -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(app): start at login and single instance`.

### Task 2: Hook safety: translocated macOS app, uninstall command, repair offer on start

**Files:** Modify `app/src-tauri/src/hooks.rs`, `app/src-tauri/src/hook_mode.rs`, `app/src-tauri/src/main.rs`.

**Interfaces:**
- Produces: `hooks::install_blocker(exe: &Path) -> Option<&'static str>`; `hooks::remove_all(env: &HookEnv, running: &[String], installed: &[String]) -> Vec<HookRow>` (native + each `installed` distro that is running); `hook_mode::admin_mode(args) -> Option<i32>` handling `aitl uninstall-hooks --aitl-v1` (always exit 0, no output); `hooks::needs_attention(rows: &[HookRow]) -> bool` (any `NeedsRepair`).

- [ ] **Step 1: Failing tests** in `hooks.rs`: `install_refused_from_translocated_path` (exe `/private/var/folders/x/AppTranslocation/ABC/d/AI Traffic Lights.app/Contents/MacOS/aitl` → `act(Install)` returns `RowStatus::Error("Move AI Traffic Lights to Applications, then open it again.")` and the settings file is unchanged), `remove_still_allowed_when_translocated`, `remove_all_skips_stopped_distros` (installed `["Ubuntu","Old"]`, running `["Ubuntu"]` → rows for native and Ubuntu only; the WSL locator is never called for `Old`). `needs_attention_only_for_needs_repair` (`NotInstalled`, `NotRunning`, `Installed` → false; one `NeedsRepair` → true). In `hook_mode.rs`: `uninstall_hooks_args_recognized` (`["aitl","uninstall-hooks","--aitl-v1"]` → `Some(0)`; `["aitl"]` → `None`).
- [ ] **Step 2: Run** `cargo.exe test -p aitl-app hooks hook_mode` → FAIL.
- [ ] **Step 3: Implement.** `install_blocker` matches `/AppTranslocation/` in the exe path (macOS only reason today; returns `None` elsewhere). `admin_mode` runs `remove_all(&real_env(), &running_distros(), &all_distros())` inside `catch_unwind`; `main` checks it right after `hook_mode`. Spec §5.4 "re-checks on start and offers to repair": 20 s after start (off the main thread), if `needs_attention(rows)` the Settings window opens on the Sources pane (event `settings-opened` with `{pane:"sources"}`; settings.js honours it).
- [ ] **Step 4: Run** → PASS; clippy clean.
- [ ] **Step 5: Commit** `feat(app): refuse hooks from a translocated app; uninstall-hooks command`.

### Task 3: Detect the Herdr CLI inside WSL (wizard)

**Files:** Modify `app/src-tauri/src/detect.rs`, `app/ui/wizard-steps.js`, `app/ui/wizard.test.mjs`.

**Interfaces:**
- Produces: `WslInfo.herdr: Option<bool>` (None for stopped distros); `Environment.herdr_cli` true if this computer or any running distro has the Herdr socket; `Environment.herdr_cli_where: Option<String>` ("WSL: Ubuntu").

- [ ] **Step 1: Failing tests** in `detect.rs`: `herdr_probe_only_for_running_distros` (probe closure records names; stopped distro absent, its `herdr` is `None`), `herdr_cli_found_in_any_running_distro` (probe returns true for Debian → `herdr_cli == true`, `herdr_cli_where == Some("WSL: Debian")`). In `wizard.test.mjs`: `herdr_step_says_where_cli_was_found` (env `herdr_cli: true, herdr_cli_where: "WSL: Debian"` → "Found in WSL: Debian").
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.** Probe = `wsl.exe -d <d> -e sh -c 'test -S "$HOME/.config/herdr/herdr.sock"'` through `aitl_sources::wsl::cmd::output_within(.., WSL_LIMIT)`, success ⇒ found. `wsl_info` takes both probes. Wizard note: `Found in <where>` when set, else the existing text.
- [ ] **Step 4: Run** → PASS; clippy clean.
- [ ] **Step 5: Commit** `feat(app): wizard finds the Herdr CLI inside WSL`.

### Task 4: Updates (status, Check now, automatic install)

**Files:** Create `app/src-tauri/src/updates.rs`; modify `Cargo.toml`, `main.rs`, `controller.rs`, `tauri.conf.json`, `capabilities/default.json`, `app/ui/settings-view.js`, `app/ui/settings.js`, `app/ui/settings.test.mjs`.

**Interfaces:**
- Produces: `enum UpdateStatus { Idle, Checking, UpToDate, Available { version: String }, Downloading { pct: u8 }, Ready { version: String }, Error(String) }` (serde, tagged as `{"state": "...", ...}`); `fn may_restart(h: &aitl_core::Headline) -> bool`; `fn after_check(found: Option<String>, auto: bool) -> Next { Nothing, Show(UpdateStatus), DownloadAndInstall(String) }`; commands `update_status() -> UpdateStatus`, `check_updates()`, `install_update()`, `open_release_notes()`; `Targets::auto_update(on: bool)`.

- [ ] **Step 1: Owner-safe key setup.** Generate the updater key on this machine: `npx @tauri-apps/cli signer generate -w ~/.tauri/aitl-updater.key --ci` (stays outside the repo). Put the printed **public** key in `tauri.conf.json` → `plugins.updater.pubkey`; `endpoints: ["https://github.com/brunogfranca/ai-traffic-lights/releases/latest/download/latest.json"]`; `windows.installMode: "passive"`; `bundle.createUpdaterArtifacts: true`.
- [ ] **Step 2: Failing tests** in `updates.rs`: `may_restart_only_when_all_quiet` (AllQuiet → true; NeedsYou, YourMove, AllWorking → false), `after_check_auto_installs_only_when_on` (`(Some("0.2.0"), true)` → DownloadAndInstall; `(Some("0.2.0"), false)` → Show(Available); `(None, _)` → Show(UpToDate)), `check_error_is_reported_not_fatal` (`UpdateStatus::Error("…")` serialises to `{"state":"Error","message":…}`). In `settings.test.mjs`: `general_update_states` — `renderGeneral(s, "0.1.0", {state:"UpToDate"})` contains "You're up to date" and an enabled `id="check-updates"`; `{state:"Available",version:"0.2.0"}` → "Version 0.2.0 is available" and `id="install-update"`; `{state:"Checking"}` → "Checking…" with Check now disabled; `{state:"Error",message:"offline"}` → "Couldn't check for updates"; `auto_update` switch enabled; Release notes button enabled.
- [ ] **Step 3: Run** → FAIL.
- [ ] **Step 4: Implement.** Plugins: `tauri-plugin-updater = "2"`, `tauri-plugin-process = "2"`, `tauri-plugin-opener = "2"`. A background thread checks 30 s after start and every 6 h; `after_check` decides; DownloadAndInstall downloads and installs, sets `Ready`, then restarts (`app.restart()`) at the first moment `may_restart(current headline)` holds (poll the engine's last view every minute). Manual `install_update` restarts right away. Status changes emit `update-status` to the settings window. Release notes open `https://github.com/brunogfranca/ai-traffic-lights/releases/tag/v{version}`. The General pane shows status + buttons; settings.js listens to `update-status`.
- [ ] **Step 5: Run** → PASS; clippy clean; JS tests pass.
- [ ] **Step 6: Commit** `feat(app): updates: status, check now, automatic install when quiet`.

### Task 5: Installers and app icon

**Files:** Create `app/package.json` (devDependency `@tauri-apps/cli@^2`, script `"tauri": "tauri"`), `app/src-tauri/nsis/hooks.nsh`, `app/src-tauri/icons/source.png` (1024×1024); modify `tauri.conf.json`; generate `app/src-tauri/icons/*`.

- [ ] **Step 1:** Icon: the Settings app tile (dark rounded square, glowing green light) drawn as SVG, rendered to 1024×1024 PNG, then `npx @tauri-apps/cli icon app/src-tauri/icons/source.png` (writes .icns, .ico, PNGs).
- [ ] **Step 2:** `tauri.conf.json` → `bundle`: `active: true`, `targets: ["nsis", "dmg", "app"]`, `windows.nsis: { installMode: "currentUser", installerHooks: "nsis/hooks.nsh" }`, `category: "DeveloperTool"`, `shortDescription`, `copyright`. `hooks.nsh`: `NSIS_HOOK_PREUNINSTALL` runs `ExecWait '"$INSTDIR\aitl.exe" uninstall-hooks --aitl-v1'`.
- [ ] **Step 3: Verify** on Windows: `cargo.exe install tauri-cli --version "^2" --locked` then `cargo.exe tauri build --bundles nsis` in `app/src-tauri` → `target/release/bundle/nsis/AI Traffic Lights_0.1.0_x64-setup.exe` exists. (macOS bundle is verified by CI in Task 6.)
- [ ] **Step 4: Commit** `feat(bundle): per-user NSIS installer with uninstall hook removal; DMG; app icon`.

### Task 6: CI and release workflow, release script

**Files:** Create `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `scripts/release.py`, `scripts/test_release.py`, `docs/RELEASING.md`.

**Interfaces:**
- Produces: `python3 scripts/release.py X.Y.Z` sets the version in `app/src-tauri/tauri.conf.json` and `app/src-tauri/Cargo.toml`, refreshes `Cargo.lock`, commits `release: vX.Y.Z` and tags `vX.Y.Z` (no push).

- [ ] **Step 1: Failing tests** `scripts/test_release.py` (unittest, temp copies of both files): `sets_version_in_both_files`, `rejects_non_semver` (`"1.2"` → SystemExit), `refuses_dirty_tree` (mocked `git status --porcelain` output → SystemExit).
- [ ] **Step 2: Run** `python3 -m unittest scripts/test_release.py` → FAIL; implement; → PASS.
- [ ] **Step 3: `ci.yml`** on push and PR to main: ubuntu (`cargo test` workspace, `node app/ui/*.test.mjs`, `python3 -m unittest scripts/test_release.py`), windows-latest and macos-latest (`cargo clippy -p aitl-app --all-targets -- -D warnings`, `cargo test -p aitl-app`). This is the first macOS compile check that doesn't need the owner's Mac.
- [ ] **Step 4: `release.yml`** on tags `v*`: matrix `macos-latest` (`--target universal-apple-darwin`, rustup targets `aarch64-apple-darwin,x86_64-apple-darwin`) and `windows-latest`; `tauri-apps/tauri-action@v0` with `projectPath: app`, `tagName: ${{ github.ref_name }}`, `releaseName: "AI Traffic Lights ${{ github.ref_name }}"`, `releaseDraft: true`, `includeUpdaterJson: true`, `owner`/`repo` from one `env: RELEASE_REPO: brunogfranca/ai-traffic-lights`. Secrets: `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`.
- [ ] **Step 5: `docs/RELEASING.md`:** one-time secrets setup (below) and the release steps, in plain language.
- [ ] **Step 6: Push the branch; CI green on all three OSes** (fix what macOS finds). Commit `ci: tests on three OSes; signed release builds on tag`.

### Task 7: Owner: secrets, first release, checks

- [ ] **Updater key secret:** with the owner's OK, `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/aitl-updater.key` (and the password secret, empty if none).
- [ ] **Apple (owner):** create a "Developer ID Application" certificate, export `.p12`, then set `APPLE_CERTIFICATE` (base64 of the .p12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID` with `gh secret set` (typed by the owner; values never pasted into chat).
- [ ] **First release:** merge to main, `python3 scripts/release.py 0.1.0`, push the tag; CI makes a draft; owner publishes it.
- [ ] **Windows:** install from the release (SmartScreen: More info → Run anyway), go through the wizard, check every Settings pane, the popover, the light; log out and in (starts at login); launch again (popover opens, no second icon); uninstall (our hooks gone, other hooks intact).
- [ ] **Mac:** open the DMG, drag to Applications, open (no Gatekeeper warning: notarized); same checks; Liquid Glass and drag strip; nothing under the window buttons.
- [ ] **Update:** release 0.1.1; the installed 0.1.0 shows it in Settings → Check now, and with automatic updates on installs it when all is quiet.
- [ ] Record results in `docs/superpowers/spikes/README.md` ("Plan 5 checks"); commit.
