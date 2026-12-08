# Spike: tray and "Show sessions" popover (Plan 1, Task 3)

Crates: tauri 2.13.0 (features `tray-icon`, `image-png`, `macos-private-api`), tauri-plugin-positioner 2.4.0 (`tray-icon`), window-vibrancy 0.7.1. Built with plain `cargo build`; no frontend toolchain (static `dist/index.html`).

## Windows 11 (owner-verified, 6 Dec 2026)

| Check | Result |
|---|---|
| Icon visible | **Hidden in the overflow by default.** Owner pinned it by hand; then visible. Confirms the wizard must teach pinning. |
| Live icon updates (`TrayIcon::set_icon` every 2 s) | Works. |
| Right-click menu | Correct: Show sessions, Dismiss all, separator, Settings…, Check for updates, Quit. `show_menu_on_left_click(false)` keeps left-click free. |
| Left-click opens popover | Works (`TrayIconEvent::Click { button: Left, button_state: Up }`). |
| Placement | `Position::TrayBottomCenter` put the window's top at the icon, mostly **below the screen edge**. Fixed with **`move_window_constrained(Position::TrayCenter)`**: above a bottom taskbar, flips below a top one, kept on-screen. Owner: fully visible. |
| Mica | `window_vibrancy::apply_mica(&window, None)` → `Ok(())`; owner confirmed the look and readability. |
| Hide on outside click | Works via `WindowEvent::Focused(false)` → `hide()`. |
| Click the icon while open | Without a guard it would close then reopen: blur fires 73–87 ms before the tray click arrives (logged 3 times). A **250 ms reopen guard** after a blur-hide fixes it; owner saw no flicker. |
| Light/dark mode | Readable (CSS `prefers-color-scheme`). |
| Second monitor / taskbar elsewhere | **Not tested** (no second monitor). Best effort. The macOS code converts the click rect with the popover window's scale factor, which may be wrong across mixed-DPI monitors. |

Window config that worked: `decorations: false`, `transparent: true`, `alwaysOnTop: true`, `skipTaskbar: true`, `resizable: false`, `visible: false`, 320×300. `tauri.conf.json` `macOSPrivateApi: true` requires the `macos-private-api` cargo feature or the build script fails ("features ... does not match the allowlist").

## macOS 26 (owner-verified, 6 Dec 2026)

| Check | Result |
|---|---|
| Menu bar icon, live colour updates, no Dock icon | Works (`app.set_activation_policy(ActivationPolicy::Accessory)`). |
| Right-click menu, left-click opens popover | Works. |
| Liquid Glass | `apply_liquid_glass(&w, NSGlassEffectViewStyle::Regular, None, Some(18.0))` → `Ok(())`; owner confirmed the glass. Spike-only polish issues seen: a dark square frame/shadow behind the rounded glass at the corners, window taller than its content, "Dismiss all" button unreadable in dark mode. |
| Focus | The frontmost app keeps focus. |
| Over a full-screen app | **Attempt 1 failed:** a plain window with `CanJoinAllSpaces | FullScreenAuxiliary` (behaviour 257) at `NSStatusWindowLevel` (25), set via `objc2-app-kit`, did not appear over a full-screen app. **Attempt 2 works:** convert it to a non-activating **NSPanel** with `tauri-nspanel` (git, branch `v2.1`, 2.1.1): `to_panel::<PopoverPanel>()`, `set_level(PanelLevel::Status)`, `add_style_mask(nonactivating_panel)`, `set_collection_behavior(full_screen_auxiliary + can_join_all_spaces)`, `show_and_make_key()`. |
| Hide on outside click | Via the panel's `window_did_resign_key` event (`panel_event!`) → `hide()`. Clicking another app hides it. |
| Placement | `move_window_constrained(Position::TrayCenter)` put the window's top at the icon's top, **covering the dot**. Fixed by moving it to the icon's bottom edge, taken from the `TrayIconEvent::Click` rect (physical px). Then clicking the dot closes the popover cleanly. |

Not covered: clicking empty menu-bar space (not another app) may not hide the panel, because the panel doesn't resign key. If that matters, add a global mouse-down monitor in Plan 4.

## Consequences for Plan 4

- Liquid Glass route: the `window-vibrancy` crate function (`apply_liquid_glass`), no extra plugin. Its fallback relies on it returning `Err` before macOS 26 (untested); Plan 4 should add an explicit OS-version check.
- Placement: `move_window_constrained(Position::TrayCenter)` on Windows; on macOS, the same and then move the window to the tray icon's bottom edge (from the click rect).
- macOS popover = non-activating NSPanel via `tauri-nspanel` (required for full-screen apps); hide on `window_did_resign_key`.
- Real popover CSS: no square shadow behind the rounded glass (try `shadow: false` and let the glass draw the edge), size the window to its content, test dark mode.
- Keep the blur-hide + 250 ms reopen guard.
- Wizard step "pin the icon" is required on Windows 11.
