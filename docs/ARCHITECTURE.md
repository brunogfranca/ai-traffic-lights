# Architecture

Tally Light (formerly AI Traffic Lights) watches AI coding agent sessions (Claude Code via hooks, including the Claude app's Code tab; Herdr via its sockets) and shows the most urgent state in the tray, in a popover and on a Luxafor light. Design history: `docs/superpowers/specs/` (start with `2026-12-06-cross-platform-app-design.md`).

## Layout

```
crates/aitl-core      Pure rules engine. No I/O; time enters only as now_ms.
crates/aitl-sources   Everything that talks to the outside: hooks, listener, Herdr CLI,
                      Herdr desktop app (herdr-core), WSL relay, hook installer, hub.
crates/aitl-dev       Old development harness (pre-app); still builds, rarely needed.
app/src-tauri         The app (binary `aitl`): Tauri shell, engine thread, light, windows.
app/ui                Static HTML/JS/CSS pages: popover (index.html), settings, wizard.
scripts/              release.py (version + tag), shoot-ui.py (screenshot checks).
```

The workspace's `default-members` leave out `app/src-tauri` because it needs GTK on Linux. The app builds and tests on Windows and macOS only.

## Flow

```
hooks / Herdr / Herdr app ──► aitl-sources hub ──► Message ──► engine thread (owns Core)
                                                                │  Core::update(msg, now_ms) -> Vec<Effect>
                                                                ├─► light thread (Luxafor over hidapi)
                                                                ├─► sound thread (rodio; Effect::Alert → chosen sound)
                                                                ├─► tray icon
                                                                └─► popover (emit "view")
Settings / wizard pages ──► Tauri commands ──► Controller ──► Targets (core config, hub, autostart, updates)
```

- **Functional core, imperative shell.** `aitl_core::Core` is the only place behaviour rules live: blink sequences, which state wins, dismissals and session ownership. Everything else feeds it `Message`s and carries out its `Effect`s. A new rule should go in the core with a test in `crates/aitl-core/tests/`.
- **Sources** are connectors. Each turns one outside system into `Message`s. Herdr (CLI, Unix socket) and the Herdr desktop app (herdr-core, JSON-RPC) are separate `Workspace`s. Windows reaches WSL through a Python relay started with `wsl.exe -d <distro>`, only for distros that are already running.
- **The Claude app:** its Code tab runs Claude Code with the user's settings, so our hooks run there too (`CLAUDE_CODE_ENTRYPOINT=claude-desktop`). It asks for permission in its own window, so `Notification` never fires; `PermissionRequest` does, sent as `ask`. Its chats (including Cowork-style chats with a folder) run on Anthropic's servers and leave nothing on the machine to watch, so Tally Light can't show them.
- **Hook mode:** the app binary is also the Claude Code hook (`aitl hook <state> --aitl-v1`). It always exits 0, silently, so a broken or missing app never affects the agent. `aitl uninstall-hooks --aitl-v1` is run by the Windows uninstaller.
- **Settings** are versioned JSON in the app config dir. They load by overlaying the file on the detected defaults, and save atomically. `Controller::apply` saves first, then touches only the `Targets` that changed.
- **Pages** are plain ES modules. Rendering is pure functions (`view.js`, `settings-view.js`, `wizard-steps.js`) tested with Node; the glue files (`popover.js`, `settings.js`, `wizard.js`) call Tauri commands and listen for events.

## Rules the code keeps (and the tests that pin them)

| Rule | Where | Test |
|---|---|---|
| Hooks fail open: exit 0, no output, ever | `app/src-tauri/src/hook_mode.rs` | `non_hook_args_return_none` and others in the module |
| Never probe or boot a stopped WSL distro | `hooks.rs`, `detect.rs`, `wsl/` | `stopped_distro_is_not_running_and_untouched`, `detect_never_probes_stopped_distros`, `remove_all_skips_stopped_distros` |
| Hook install/remove changes only our entries in the user's `settings.json` | `aitl-sources/src/installer/` | `crates/aitl-sources/tests/installer.rs` |
| A newer light state is never overwritten by an older blink | `aitl-core` | `crates/aitl-core/tests/light_engine.rs` |
| The popover gets the light's *live* status: pushed on open and on change, never polled from the page (a poll redraw eats clicks) | `popover.rs` (`push_current`, `watch_light`, `with_live_light`) | `current_payload_uses_live_light_status`, `light_watch_reports_only_changes` |
| Settings fits each pane's height until the person resizes it; opening it again resets to the default width and fitting. The app's own resizes don't count as the person's | `settings_fit.rs`, `main.rs` (`fit_settings`), `settings.js` (`fit`) | `a_size_it_didnt_ask_for_stops_fitting_until_reopened`, `quick_tab_changes_report_sizes_late_and_skip_some`, `the_same_size_again_is_not_a_resize` |
| Claude stopping with a background task still running stays Working for up to 60 s (`BACKGROUND_GRACE_MS`), then is Done unless it picked up again: a timer it waits on stays yellow, a dev server or a reply that waits on the person turns green | `aitl-sources/src/hook.rs` (`build_line`), `installer/wsl_hook.sh`, `aitl-core` (`pending_done`) | `stopping_with_background_tasks_running_is_background`, `crates/aitl-core/tests/background.rs` |
| Pages never overwrite `hooks_wanted`; the app tracks it on every hook install/remove | `main.rs` (`set_settings`, `hook_action`) | `wanted_follows_install_and_remove`, `needs_attention_when_a_wanted_hook_was_removed` |
| Once a Herdr session has sent its snapshot, any end is `Lost` (so "disconnected" follows) | `aitl-sources/src/herdr/session.rs` | `herdr_gone_right_after_the_snapshot_is_a_lost_session` |
| Updates install only when all is quiet, and only with automatic updates still on; one check or install at a time | `updates.rs` | `may_restart_only_when_all_quiet`, `quiet_install_respects_the_setting`, `a_ready_or_busy_update_is_not_checked_again` |
| A permission question (`ask`) shows as Needs you only if still open after 1.5 s (`ASK_GRACE_MS`), dated from when it was asked: the Claude app answers some at once. Only its own tool finishing (same `tool_name`), a new prompt, Done, End or Blocked settles it, not a parallel subagent's tool | `aitl-core` (`asks`, `show_due_asks`) | `crates/aitl-core/tests/ask.rs` |
| An update that adds a hook upgrades exactly an older version's set of ours quietly (`ADDED_LATER`), only where hooks are wanted; hooks pointing elsewhere, hooks the person deleted, or an upgrade that can't run still ask the person | `merge::is_outdated`, `Action::Upgrade`, `hooks::upgrade_outdated` | `an_older_complete_set_is_outdated_and_upgrades`, `only_an_older_set_is_outdated`, `outdated_hooks_are_upgraded_only_where_wanted`, `an_upgrade_that_cant_run_keeps_the_repair_prompt` |
| A sound alerts exactly when a blink would start (entering Needs you or Done), whatever the light mode; never for Working; a snapshot repeating a known state doesn't alert (a first sighting, e.g. after a reconnect, does, like a blink) | `aitl-core` (`announce` → `Effect::Alert`) | `crates/aitl-core/tests/alerts.rs` |
| One sound at a time: alerts are dropped while one plays, a preview interrupts; no audio device never crashes the app | `app/src-tauri/src/sound.rs` (`run`) | `busy_player_drops_alerts_but_preview_interrupts`, `player_survives_without_output` |
| macOS window/panel work runs on the main thread | `main.rs` (single-instance callback), `popover.rs` | none (CI compiles macOS; check on a Mac) |
| Every OS- or user-sourced string in a page is escaped | `view.js`, `settings-view.js`, `wizard-steps.js` (`esc`) | `escapes_*` tests in `app/ui/*.test.mjs` |

## Windows, materials and looks

- All three windows use the dark "Signal" look (`app/ui/signal.css`, `app/ui/popover.css`). The window is transparent and the OS draws glass behind it:
  - **macOS 26:** Liquid Glass.
  - **Older macOS:** vibrancy.
  - **Windows 11 22H2 and later (build ≥ 22523):** Acrylic.
  - **Windows 11 21H2:** Mica.
  - **Windows 10:** solid.

  The choice is `material::choose`, and pages get `data-os` from the `os_style` command.
- The popover is frameless, so on Windows 11 it asks DWM for rounded corners (`material::round_corners`).
- On macOS the popover is a non-activating NSPanel (`tauri-nspanel`), so it can show over full-screen apps.

## Shipping

- Start at login (`tauri-plugin-autostart`), single instance (a second launch opens the popover; a macOS reopen too), and in-app updates (`tauri-plugin-updater`, signed, from GitHub Releases `latest.json`).
- Installers:
  - **Windows:** a per-user NSIS installer. `app/src-tauri/nsis/hooks.nsh` removes our hooks and the login entry on a real uninstall.
  - **macOS:** a universal DMG, signed and notarized.
- CI (`.github/workflows/ci.yml`) tests on Linux, Windows and macOS on every push. `release.yml` builds a draft release on a `v*` tag. Steps: `docs/RELEASING.md`.

## Fixed identifiers

Short name `aitl` and bundle id `io.github.brunogfranca.aitl`. They appear in hook markers, socket and pipe names, config dirs, the autostart entry and the updater identity. Changing them breaks updates and orphans hooks; the display name can change freely.

## Sounds

The alert sounds live in `app/src-tauri/sounds/` and are bundled with `include_bytes!` (`sound::bytes`, `sound::ALL`). Pulse, Knock, Bell, Chime and Ping are synthesised WAVs from `scripts/make-sounds.py` (change a recipe and re-run it). Blocked, Ding and Soft chime are the owner's MP3s, bundled as-is. Every sound must be under 2 s (`every_sound_name_has_audio`), so the stall check (`LONGEST_SOUND`, 2.5 s) never cuts one off. `cargo run -p aitl-app --example sound_check` plays them all through the default device. Settings live under `sound` (per alert: sound, volume, muted) and default to `None`.
