# Plan 4c: Signal look for the wizard and Settings

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Restyle the setup wizard and Settings window to the approved "B translucent" look.

**Architecture:** Same pages, same pure render functions (`settings-view.js`, `wizard-steps.js`) with new markup;
one shared stylesheet; the Rust side only changes window config and applies the OS material.

**Tech Stack:** Tauri 2, window-vibrancy, static HTML/CSS/JS, Node tests.

**Spec:** `docs/superpowers/specs/2026-12-07-signal-ui-design.md`

## Global Constraints

- No behaviour change: same settings fields, same `data-field` paths, `applyChange` unchanged.
- Every OS- or user-sourced string is escaped (`esc`).
- No network: fonts bundled under `app/ui/fonts/` with their licence.
- Dark only. Body tint `rgba(12,13,18,.64)`; panels `rgba(18,20,27,.84)`; Windows 10 solid `#0c0d10`.

## Review Focus

- Windows 10 (no Mica): pages must be solid and readable, not transparent-black-on-nothing.
- macOS overlay title bar: content must not sit under the window buttons.
- Light pane with no light connected: everything disabled, no broken preview.
- A hook row in Error state: message escaped and visible; Retry button present.
- Wizard on macOS (no WSL/pin steps): progress and "i / n" count the real number of steps.

---

### Task 1: Settings view markup

**Files:** `app/ui/settings-view.js`, `app/ui/settings.test.mjs`

- [ ] Failing tests (update the existing ones to the new markup, keep their intent):
  `general_shows_left_click_choice`, `sources_shows_herdr_app_machines_note`, `sources_rows_show_status_and_buttons`
  (status dot class per status; Error text escaped with a Retry button; no button for Not running),
  `light_disabled_without_device`, `light_modes_and_sliders_reflect_settings` (mode buttons: `data-field="light.done"
  data-value="BlinkThenOff" aria-pressed="true"`), `escapes_distro_names`, `apply_change_updates_nested_fields`,
  new `switches_are_role_switch` (`role="switch"` with `aria-checked`), new `wave_points_follow_mode`
  (`wavePoints("Off")` is flat at the bottom, `wavePoints("BlinkThenDim")` has 3 drops then ends at the dimmed level,
  `"BlinkThenOff"` ends at 0), new `preview_follows_headline` (`lightPreview({view:{headline:{NeedsYou:{name:"a"}}}})`
  → red "Needs you"; `AllQuiet` or no payload → grey).
- [ ] Implement `renderGeneral`, `renderSources`, `renderLight(s, lightStatus, preview)`, `wavePoints(mode)`,
  `lightPreview(payload)`. Run `node app/ui/settings.test.mjs` → all passed. Commit.

### Task 2: Wizard step markup

**Files:** `app/ui/wizard-steps.js`, `app/ui/wizard.test.mjs`

- [ ] Failing tests: existing ones kept; new `steps_have_glow` (`glow("welcome")` red, `"wsl"`/`"light"` amber, `"pin"`
  blue, `"done"` green), `choices_render_as_switches`, `wsl_fix_has_copy_button` (`data-copy="sudo apt install python3"`),
  `progress_counts_real_steps` (`progress(env,state,i)` → `{ n, pct }`, mac n = 5).
- [ ] Implement. Run `node app/ui/wizard.test.mjs` → all passed. Commit.

### Task 3: Stylesheet, pages, fonts

**Files:** create `app/ui/signal.css`, `app/ui/fonts/SpaceGrotesk.woff2`, `app/ui/fonts/OFL.txt`; modify
`settings.html`, `settings.js`, `wizard.html`, `wizard.js`; delete `settings.css`, `wizard.css`.

- [ ] Pages set `data-os` from `os_style` (as the popover does) and a `mac` top inset; settings tabs on top; mode
  buttons and switches call `applyChange`; the Light pane polls `current_view` every 2 s while visible for the preview;
  wizard Copy uses `navigator.clipboard.writeText` and says "Copied". JS tests still pass. Commit.

### Task 4: Windows: transparent, dark, material

**Files:** `app/src-tauri/tauri.conf.json`, `app/src-tauri/src/popover.rs` (make `apply_material` pub, take a
`dark: bool`), `app/src-tauri/src/main.rs`.

- [ ] Settings and wizard: `transparent: true`, `titleBarStyle: "Overlay"`, `hiddenTitle: true`; at setup
  `set_theme(Some(Theme::Dark))` and `apply_material`. Clippy clean; `cargo test -p aitl-app` passes. Commit.

### Task 5: Owner checks

- [ ] Windows: wizard (all steps) and every Settings pane look like the mockups; readable over a bright wallpaper.
- [ ] Mac: same, with Liquid Glass; nothing under the window buttons.
