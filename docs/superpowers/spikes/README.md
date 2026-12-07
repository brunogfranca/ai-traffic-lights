# Spike results (Plan 1)

Notes: [toolchain](toolchain.md) · [luxafor](luxafor.md) · [tray](tray.md) · [wsl-relay](wsl-relay.md). Verified on Windows 11 + WSL2 and macOS 26 by the owner, 6 Dec 2026.

## Changes to carry into Plans 3–5 (spec assumptions that changed)

- **Herdr:** status events need a per-pane subscription; subscribe globally to `pane.created`, `pane.closed`, `pane.agent_detected` and add one per agent pane. `done` = finished while unseen; a watched finish goes to `idle`. **Owner decision (6 Dec 2026): keep it** — in Herdr mode only unseen finishes blink green.
- **Luxafor:** always send the report-id form (works on both OSes; the other form fails silently on Windows). No lock on Windows: detect the `LuxaforApp` process instead of an "in use" error.
- **Popover:** Windows `move_window_constrained(TrayCenter)`; macOS NSPanel via `tauri-nspanel` (pin the git commit in Plan 5) placed at the icon's bottom edge, hidden on resign-key. `macos-private-api` cargo feature is mandatory.
- **WSL:** relay via `wsl.exe` + base64 script is lossless and fast (RTT 13 ms, burst p95 42 ms). Detect running distros with `WSL_UTF8=1 wsl.exe -l --running --quiet`; filter out `docker-desktop`.

## Open risks, ranked (not answered by the spikes)

1. **Never boot WSL:** the hook installer's re-check through `\\wsl$\<distro>` likely boots a stopped distro; gate it on the running-distro poll.
2. **Relay lifecycle:** distro shutdown mid-connection, orphaned python relay after killing `wsl.exe`, a second relay unlinking the hook socket, hooks lost during restarts (a lost Stop leaves yellow for 10 min). Test from a Windows terminal.
3. **`HERDR_PANE_ID` in our hook inside a pane**, and the `pane.agent_detected` path for panes opened after the relay starts. (Hook-before-Herdr double counting is already handled in the core: Herdr takes over Claude rows when it confirms the pane.)
4. **Herdr restart/reconnect** and the "Herdr not running" path.
5. **Luxafor on macOS with another program holding it**; periodic rescan for the status dot.
6. **Mixed-DPI / second monitor** placement.
7. Minor: `nc -U` fallback, Liquid Glass before macOS 26, Windows 10 fallback, square shadow behind the glass.
