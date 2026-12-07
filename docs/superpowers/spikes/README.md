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

## Plan 3 checks (Windows 11 + WSL2, owner-run, 7 Dec 2026)

Run with `aitl-dev install-hooks` / `--wsl Ubuntu`, then `aitl-dev run --herdr --wsl Ubuntu`.

| Check | Result |
|---|---|
| Hooks installed next to existing ones (vibesignal, Herdr's SessionStart) | Yes; backups written; `remove-hooks` restored identical content (byte-identical after the key-order fix) |
| WSL Claude in a plain terminal | Tracked through the relay (`dev` sessions, working → done) |
| Claude inside a Herdr pane | Hook lines carry `HERDR_PANE_ID` (`w5:p1`) and are dropped; the pane appears **once**, via Herdr events |
| Herdr through the relay | Snapshot + per-pane status events. **Bug found and fixed:** real Herdr closes a connection after a one-off reply; the session now subscribes on a separate long-lived connection |
| Native Windows Claude | **Not tested** (owner has Claude only in WSL). Which shell runs hooks on Windows is still unknown; commands use forward slashes and no quotes so sh and PowerShell both work |
| WSL shutdown mid-run / never booting WSL | **Not tested**: `wsl --shutdown` would kill the Claude session running the check. Do it from a Windows terminal without a WSL Claude session |
| macOS: Claude in a terminal | Tracked through hooks (working → done, blinks, session end turns it off) |
| macOS: Herdr | **No Herdr server on the Mac.** The owner uses the **Herdr desktop app**, whose terminals set only `HC_SCOPE`, `HC_TERMINAL_ID`, `HC_TERMINAL_SOCKET` (`~/.local/state/herdr-core/default/default.sock`), no `herdr` CLI, no `~/.config/herdr/herdr.sock`, no `HERDR_PANE_ID`. Sessions there are tracked by hooks, with no double counting |

**Finding (7 Dec 2026):** the Herdr integration targets the `herdr` CLI workspace server (documented socket API). The Herdr desktop app's own terminal layer ("herdr-core") is undocumented (herdr.dev docs cover only the CLI). Desktop-app-only users, including the owner, are fully covered by Claude hooks. Proposed: keep the CLI integration; the wizard's "Do you use Herdr?" step detects a running Herdr server; ask the Herdr developers about a public agent-status API in the desktop app.

## Plan 3b checks (Herdr app source, Windows 11 + WSL2, 7 Dec 2026)

`aitl-dev run --herdr-app --wsl Ubuntu` against the Windows Herdr app's core (named pipe), which aggregates `wsl-ubuntu` and `macbook`.

| Check | Result |
|---|---|
| All machines (default) | 19 terminals, 15 with an agent: 4 WSL + 11 Mac sessions, named by title with machine prefixes ("macbook · EAS init") |
| This session through Herdr app and hooks | Hook line labelled `(HerdrApp, "wsl-ubuntu/t5")` (relay learned WSL's core id, mapped via the Windows core's machine list); the session appears **once** |
| This computer only | Windows terminal + the 4 WSL sessions; all Mac sessions hidden |
| Hooks removed afterwards | settings.json byte-identical to the backup |
| macOS | Pending (Step 6) |

## Plan 4a checks (the running app, 7 Dec 2026)

| Check | Windows 11 + WSL2 | macOS 26 |
|---|---|---|
| Tray / menu-bar dot follows the headline; menu items | ✓ | ✓ (no Dock icon) |
| Popover placement and material | ✓ above the icon (next to the overflow flyout while unpinned), dark mode, sized to content | ✓ below the dot, Liquid Glass, over full-screen apps, no focus steal |
| Contents (Herdr app all machines, hooks deduped) | ✓ "wsl-ubuntu · …" sessions | ✓ |
| Luxafor behaviour, dismiss, replug | ✓ | ✓ |
| Build fixes | — | two macro scoping fixes for `tauri-nspanel` |
| Final-review fixes (Quit turns light off, Alt+F4 hides, no console flash, silent-replug recovery) | ✓ (release build; no console noticed) | Quit/Show-sessions placement covered by the Mac check |
