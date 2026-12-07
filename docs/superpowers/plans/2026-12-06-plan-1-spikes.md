# Plan 1: Risk Spikes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Answer the three risks the design names (WSL relay + hook latency, tray popover polish, Luxafor over `hidapi`) with throwaway code and a written findings note each, before any product code depends on them.

**Architecture:** Each spike is a standalone, throwaway program under `spikes/<name>/`. Spikes get no TDD and minimal tests; their deliverable is a findings note in `docs/superpowers/spikes/<name>.md` that Plans 3–5 build on. Nothing in `spikes/` is imported by the product.

**Tech Stack:** Rust (stable), Tauri 2, `hidapi` crate, `window-vibrancy`, `tauri-plugin-positioner`, `tauri-nspanel`, Python 3 (relay script inside WSL only), PowerShell.

**Spec:** `docs/superpowers/specs/2026-12-06-cross-platform-app-design.md` (§5.2 WSL relay, §5.3 popover and Luxafor, §8 spikes)

## Global Constraints

- Supported targets: macOS 26 (owner's Mac) and Windows 11 + WSL2 (owner's PC). Older macOS / Windows 10 are best effort: note fallback behaviour, don't block on it.
- Luxafor VID/PID `04D8:F372`; colour command `[0x00 report-id, 0x01, 0xFF, R, G, B, 0, 0, 0]`.
- Nothing is installed inside WSL except what a spike explicitly writes to the scratch path it names; remove it at the end of the spike.
- The owner is the only person who can see the light and the popover: every visual check is a hand-off step where the owner reports what they saw. Never claim a visual result yourself.
- Hardware/OS steps marked **[Windows]** run on the owner's PC, **[Mac]** on the owner's Mac (the owner runs these or opens a Claude Code session there).

## Review Focus

- The Luxafor desktop app holding the device: the spike must show what error `hidapi` returns so Plan 4 can word the "in use" message.
- WSL distro stopped when the relay starts: record exactly what `wsl.exe -d <distro> -e …` does (boots the VM?), since the design forbids booting it.
- Burst of hooks (PostToolUse fires per tool call): latency must be measured under a burst, not one call.
- Popover on a secondary monitor / different scaling on Windows: positioner must place it next to the tray, not off-screen.
- Clicking the tray icon while the popover is open: must close, not close-then-reopen.

---

### Task 1: Toolchains

**Files:**
- Create: `docs/superpowers/spikes/toolchain.md`

- [ ] **Step 1 [Windows]: Install Rust and build prerequisites**

Run in PowerShell: `winget install --id Rustlang.Rustup -e` then `winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`. WebView2 ships with Windows 11.
Expected: `cargo --version` and `rustc --version` print versions in a new PowerShell.

- [ ] **Step 2 [WSL]: Install Rust for core development**

Run: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y` (WSL is the owner's dev environment; Plan 2's core crate builds and tests here).
Expected: `cargo --version` prints a version.

- [ ] **Step 3 [Mac]: Install Rust and Xcode command line tools**

Run: `xcode-select --install` (if not present), then the same rustup command as Step 2.
Expected: `cargo --version` prints a version.

- [ ] **Step 4: Install the Tauri CLI on Windows and Mac**

Run: `cargo install tauri-cli --version "^2" --locked`
Expected: `cargo tauri --version` prints `tauri-cli 2.x`.

- [ ] **Step 5: Record versions and commit**

Write the exact versions (rustc, cargo, tauri-cli, MSVC, macOS, Windows build) to `docs/superpowers/spikes/toolchain.md`.

```bash
git add docs/superpowers/spikes/toolchain.md
git commit -m "docs: record toolchain versions for spikes"
```

---

### Task 2: Spike — Luxafor over `hidapi`

**Files:**
- Create: `spikes/luxafor/Cargo.toml`, `spikes/luxafor/src/main.rs`
- Create: `docs/superpowers/spikes/luxafor.md`

- [ ] **Step 1: Write a CLI `luxafor-spike <cmd>` with `hidapi = "2"`**

Commands: `list` (print every HID device matching `04D8:F372` with path, usage page, interface), `color <r> <g> <b>` (write the 9-byte command with leading `0x00`), `color-noprefix <r> <g> <b>` (8 bytes, no report-id), `cycle` (red, green, yellow `255,180,0`, off, 1 s each), `hold` (open the device and sleep 60 s, to simulate another app holding it).

- [ ] **Step 2 [Windows]: Run with the Luxafor app closed**

Run: `cargo run -- list`, then `color 255 0 0`, then `color-noprefix 0 255 0`, then `cycle`.
Expected: owner reports which commands changed the light. (The prototype predicts: prefixed works, unprefixed is silently ignored.)

- [ ] **Step 3 [Windows]: Busy device**

Start the Luxafor desktop app (or `cargo run -- hold` in another terminal), then run `color 255 0 0`.
Expected: record the exact error type/message from `open` and from `write`, or that the write "succeeds" with no light change.

- [ ] **Step 4 [Mac]: Repeat Steps 2–3**

Expected: owner reports which variant works on macOS and the busy-device behaviour.

- [ ] **Step 5 [Windows + Mac]: Hot-plug**

Unplug and replug during `cycle` (extend it to loop and reopen on error).
Expected: record the error on unplug and whether reopening by VID/PID recovers.

- [ ] **Step 6: Write findings and commit**

`docs/superpowers/spikes/luxafor.md`: working byte layout per OS, busy-device signal, unplug signal, recovery method, any device-path/interface selection needed.

```bash
git add spikes/luxafor docs/superpowers/spikes/luxafor.md
git commit -m "spike: Luxafor over hidapi on Windows and macOS"
```

---

### Task 3: Spike — tray and "Show sessions" popover

**Files:**
- Create: `spikes/tray/` (a `cargo tauri init` app: `src-tauri/`, `index.html`)
- Create: `docs/superpowers/spikes/tray.md`

- [ ] **Step 1: Tray with menu and click events**

Tray icon (a coloured dot PNG; swap between red/green/yellow/grey every 2 s to prove live updates), tooltip, native right-click menu with exactly: Show sessions, Dismiss all, separator, Settings…, Check for updates, Quit. Log every `TrayIconEvent` (button, state) to stdout. Disable the menu on left click (`show_menu_on_left_click(false)`).

- [ ] **Step 2: Popover window**

A frameless, transparent, always-on-top, hidden-by-default window (~320×300) showing the approved "headline first" layout with static content (copy the mockup's markup). Left click toggles it; position with `tauri-plugin-positioner` `Position::TrayCenter` (macOS) / `TrayBottomCenter` (Windows). Hide on focus loss, with a 250 ms guard after hide during which a tray click does not reopen it.

- [ ] **Step 3: Platform materials**

Windows: `window_vibrancy::apply_mica` (fallback `apply_acrylic`). macOS: `apply_liquid_glass` from `window-vibrancy` on macOS 26 behind a runtime availability check, else `apply_vibrancy(NSVisualEffectMaterial::Popover)`. macOS: convert the window to a panel with `tauri-nspanel` (non-activating, joins all spaces / full-screen auxiliary), and set activation policy `Accessory` (no Dock icon).

- [ ] **Step 4 [Windows]: Owner checks**

Checklist the owner answers: icon visible after pinning; right-click menu items correct; left-click opens popover next to the tray; Mica visible; clicking elsewhere hides it; clicking the tray icon while open closes it (no flicker reopen); popover placement with the taskbar on a second monitor if available; light/dark mode follow.

- [ ] **Step 5 [Mac]: Owner checks**

Same checklist plus: Liquid Glass visible; no Dock icon; popover appears over a full-screen app; does not steal focus from the frontmost app; menu bar icon looks right in light and dark menu bars.

- [ ] **Step 6: Write findings and commit**

`docs/superpowers/spikes/tray.md`: plugin versions that worked, exact APIs used, each checklist result, workarounds needed, and which Liquid Glass route (crate function vs plugin) to use.

```bash
git add spikes/tray docs/superpowers/spikes/tray.md
git commit -m "spike: tray popover with Mica and Liquid Glass"
```

---

### Task 4: Spike — WSL relay and hook latency

**Files:**
- Create: `spikes/wsl-relay/relay.py` (runs inside WSL, passed via stdin; nothing installed)
- Create: `spikes/wsl-relay/hook.sh` (copied by the spike to `~/.cache/aitl-spike/hook` and removed at the end)
- Create: `spikes/wsl-relay/Cargo.toml`, `spikes/wsl-relay/src/main.rs` (Windows host)
- Create: `docs/superpowers/spikes/wsl-relay.md`

- [ ] **Step 1: Relay script**

`relay.py` (stdlib only): listens on a Unix socket `~/.cache/aitl-spike/hook.sock`, forwards each received line to stdout prefixed `hook `; connects to `$HOME/.config/herdr/herdr.sock`, subscribes to `pane.agent_status_changed` (request shape from `herdr api schema`), and forwards each event to stdout prefixed `herdr `; also handles a `snapshot` request line on stdin by issuing Herdr's snapshot call and printing the reply prefixed `snapshot `.

- [ ] **Step 2: Hook script**

`hook.sh`: reads stdin JSON, adds `HERDR_PANE_ID` and a send timestamp (ns), writes one line to the relay socket with a 300 ms timeout, always exits 0. Try `python3` first, `nc -U -q0` as fallback.

- [ ] **Step 3: Windows host**

Rust binary that starts `wsl.exe -d <distro> -e python3 -` with `relay.py` piped to stdin, reads stdout lines, and for each `hook` line prints the latency (receive time on Windows minus the hook's send timestamp; both clocks are the same machine). Restarts the relay with backoff if it exits.

- [ ] **Step 4 [Windows]: Measure**

(a) one hook call, (b) a burst of 50 hook calls fired in parallel, (c) a real Claude Code session in WSL with the spike hook added temporarily to a *test* settings file via `claude --settings <file>` (do not touch the owner's real settings).
Expected: record p50/p95 latency and hook process wall time for each. Target from the design: hook process wall time well under Claude's 10 s timeout; aim < 100 ms.

- [ ] **Step 5 [Windows]: Herdr through the relay**

Run Claude inside a Herdr pane; change its state (prompt, permission prompt, finish).
Expected: `herdr` lines arrive with pane id and status; the hook line from that pane carries the same `HERDR_PANE_ID`.

- [ ] **Step 6 [Windows]: WSL stopped and restart behaviour**

`wsl --shutdown`, then start the host.
Expected: record whether `wsl.exe -d` boots the distro (design forbids booting), and test detection via `wsl.exe -l --running` (output encoding is UTF-16LE: record how to parse it). Record what happens to the host when the distro is shut down while connected.

- [ ] **Step 7: Clean up, write findings, commit**

Remove `~/.cache/aitl-spike` in WSL. `docs/superpowers/spikes/wsl-relay.md`: latency numbers, Herdr request/response shapes actually observed (subscribe, event, snapshot), the running-distro detection method, failure modes and recommended supervisor behaviour.

```bash
git add spikes/wsl-relay docs/superpowers/spikes/wsl-relay.md
git commit -m "spike: WSL relay, Herdr subscription and hook latency"
```
