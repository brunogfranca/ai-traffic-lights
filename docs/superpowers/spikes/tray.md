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
| Second monitor / taskbar elsewhere | **Not tested** (no second monitor). Best effort; the constrained positioner is the mitigation. |

Window config that worked: `decorations: false`, `transparent: true`, `alwaysOnTop: true`, `skipTaskbar: true`, `resizable: false`, `visible: false`, 320×300. `tauri.conf.json` `macOSPrivateApi: true` requires the `macos-private-api` cargo feature or the build script fails ("features ... does not match the allowlist").

## macOS 26

Pending: owner runs the spike on the Mac (`cargo run` in `spikes/tray/src-tauri`) and checks: Liquid Glass (`apply_liquid_glass(&w, NSGlassEffectViewStyle::Regular, None, Some(18.0))`, falls back to `apply_vibrancy(Popover)`), no Dock icon (`ActivationPolicy::Accessory`), placement under the menu bar icon, appears over a full-screen app, doesn't steal focus, icon in light/dark menu bar. `tauri-nspanel` was not added yet; add it only if the full-screen or focus checks fail.

## Consequences for Plan 4

- Use `move_window_constrained(Position::TrayCenter)` on both OSes (the plugin flips per OS).
- Keep the blur-hide + 250 ms reopen guard.
- Wizard step "pin the icon" is required on Windows 11.
