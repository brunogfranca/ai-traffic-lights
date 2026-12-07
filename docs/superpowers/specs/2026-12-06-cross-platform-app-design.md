# AI Traffic Lights — cross-platform app design

Status: draft for approval · 2026-12-06 · placeholder product name "AI Traffic Lights" (final name TBD, must not contain "Claude")

## 1. Intent

Today this repo is a personal setup: vibesignal installed on one Windows machine, two hand-applied patches, a Python tray icon, and Claude Code hooks that reach Windows from WSL. It works, but only someone who can read Python and edit `settings.json` can install or repair it.

The goal is a published app that regular users, not developers, install with a normal installer on Windows or macOS and never configure by hand or with an AI's help. It shows at a glance whether their AI coding agents are working, waiting for them, or done. It does that in the tray / menu bar, and on a USB busylight if they own one.

## 2. Goals, non-goals, anti-goals

**Goals (v1)**
- Native installers for Windows and macOS, signed, with in-app updates.
- Status-first: the tray icon and popover are the product and work with no hardware. A light is an optional extra.
- Sources at launch: **Claude Code** on macOS, native Windows and WSL; **Herdr** on macOS and inside WSL (Herdr does not run natively on Windows, so on Windows it is WSL-only). Windows users who run Claude and/or Herdr inside WSL must work from day one.
- Indicators at launch: tray/menu-bar icon + popover, and **Luxafor** lights (Flag 2 is the tested model).
- First-run setup wizard; everything afterwards adjustable in Settings. The app installs, repairs and removes its own hooks.
- Built so a new source (another agent harness or workspace manager) or a new light model is one new connector, not changes across the app.

**Non-goals (v1)**
- Linux as a host OS (WSL is supported only as a place sources run, with the app on Windows).
- The Claude desktop app (Chat, Cowork): no hooks exist to listen to.
- Lights other than Luxafor. Other busylights come later, one connector each, when they can be tested.
- System notifications and sounds (easy to add later as another indicator; left out to keep v1 small — builder's call to revisit).
- Mac App Store / Microsoft Store distribution.

**Anti-goals** (failures even if it technically works)
- Any step in normal use that needs a terminal, a config file edit, or an AI.
- Counting the same agent session twice, or a light that disagrees with reality (e.g. "clear" wiping sessions that are still working, then flicking back).
- An old blink or dim overwriting a newer state (a real bug class we hit in the prototype).
- Failing closed: if the app is not running or broken, the user's agents must be completely unaffected (hooks exit fast and silently).
- Breaking the user's existing Claude Code `settings.json`.

## 3. Constraints

- **Stack: Tauri 2 with a Rust core** (chosen by the owner to try Tauri/Rust; the owner knows Python, not Rust — code should favour clarity over cleverness, with comments where Rust idioms are non-obvious).
- macOS: owner already has an Apple Developer account (Developer ID signing + notarization).
- Windows: a code-signing certificate is required for SmartScreen/antivirus (e.g. Azure Trusted Signing). To be obtained.
- Windows 11 hides new tray icons in the overflow; no supported API pins them. The wizard must show the user how (no undocumented registry tricks).
- Herdr exposes events only over its Unix socket (`~/.config/herdr/herdr.sock`); there is no CLI event stream. On WSL2, Windows cannot open that socket directly.
- Claude Code hooks are short-lived processes run per event, with stdin JSON, and fail open on error or timeout.

## 4. Approaches considered

**Architecture shape**
- *Full hexagonal (layers, use-case classes, DI container)* — rejected: the domain is ~a few hundred lines (ownership, priority, dismiss, blink timing). The layering would be ceremony.
- *No resident process, file store as the bus (today's vibesignal model)* — rejected: Herdr needs a long-lived subscriber, the tray needs a process anyway, and file-lock races caused the blink-override bug class.
- **Chosen: functional core, imperative shell.** One resident app. A pure core (`state + event + now → new state + effects`) with all rules, no I/O. At the edges, connectors behind three small interfaces (Source, Indicator, Platform), wired by a plain registry from config. This gives the "turn parts on/off" property the owner wanted from ports & adapters without the layers.

**Stack**
- *Python + PySide6 (Qt), PyInstaller/Briefcase* — strongest for owner maintainability; costs: self-built updater (1–3 days, fiddly on macOS), ~60–100 MB downloads, antivirus false positives with frozen Python.
- *Native per OS (Swift + C#)* — best fit per platform, two apps forever.
- **Chosen: Tauri 2 + Rust** — built-in signed updater with GitHub Releases, ~10 MB installers, tray API, web UI for popover/wizard/settings, one codebase. Owner chose it knowingly over the Python recommendation.

## 5. Architecture

```
   Sources (edges)                 Core (pure, no I/O)               Indicators (edges)
 ┌──────────────────┐   events   ┌─────────────────────────┐ effects ┌──────────────────┐
 │ Claude hooks     │──────────▶ │ sessions + ownership    │───────▶ │ Tray icon        │
 │  (mac/win/WSL)   │            │ priority → headline     │         │ Popover (webview)│
 │ Herdr socket     │──────────▶ │ dismiss / acknowledge   │───────▶ │ Luxafor light    │
 │  (mac / WSL)     │            │ blink timeline, TTLs    │         └──────────────────┘
 └──────────────────┘   ticks ─▶ └─────────────────────────┘
          ▲                                                   Platform (edges):
          └─ IPC listener (Unix socket / named pipe / WSL relay)  autostart, hook installer,
                                                                   single instance, updater, settings store
```

### 5.1 Core

- Input messages: `SessionEvent`, `HerdrPaneSnapshot`, `UserAction` (dismiss all, dismiss one), `Tick(now)`, `ConfigChanged`.
- Output effects: `SetTray{headline, colour, sessions}`, `SetLight{rgb}` (already at the right brightness), `ScheduleTick{at}`.
- The shell owns time: it delivers `Tick`s when the core asks, so blinking and TTL expiry are deterministic and testable with a fake clock.
- No connector holds state that decides what the user sees; the core is the single source of truth. This is what makes "an old blink never overrides a newer event" true by construction: blink steps are effects computed from current state, not timers racing each other.

**Session model.** Key: `(source, session id)`. Fields: agent (`claude`, later others), project/display name, state, `since`, `herdr_pane: Option<pane id>`, `acknowledged: bool`.

**States and priority.** `blocked > done > working > idle`. (vibesignal's manual `error` state is dropped; nothing in v1 produces it.)

| State | Meaning | Default TTL (silence) |
|---|---|---|
| working | agent busy | 10 min (crash cleanup) |
| done | finished, your move | none |
| blocked | waiting for you (e.g. permission prompt) | none |
| idle | ended / nothing to show | removed |

**Persistence (owner decision):** in the popover, done and blocked sessions stay until the user dismisses them or that session sends a new event. They never fade on their own. `SessionEnd` still removes a session.

The working TTL is kept from the prototype (builder may tune). **It applies only to hook-based sources** (Claude Code), which can die without a final event. Herdr is authoritative: its sessions have no silence TTL and change only when Herdr reports a new status, a pane disappears from a snapshot, or the Herdr connection is lost (then its sessions are removed until it reconnects). An acknowledgement or dismissal holds until the source reports a *different* state; a reconnect snapshot repeating the same state does not undo it.

**Ownership rule (no double counting).** Sources have a role: *workspace manager* (Herdr) or *harness* (Claude Code). A workspace manager owns any session running inside it. Concretely: a Claude hook event carrying a Herdr pane id is dropped **iff** the Herdr source is enabled **and** the current Herdr snapshot confirms that pane exists and has an agent. Otherwise it is kept. Result: Claude inside Herdr appears once (via Herdr); a Herdr user's Claude in a plain terminal still appears; a terminal spawned from a Herdr pane (inherits the env vars but is not tracked by Herdr) is not lost. The rule lives in the core, so toggling Herdr in Settings takes effect without reinstalling hooks.

**Headline.** The highest-priority non-acknowledged session:
- Needs you (red) — "ibe-back wants permission"
- Your move (green) — "kindred-mosaic finished"
- All working (yellow) — "2 sessions busy"
- All quiet (grey) — "No active sessions"

**Dismiss all** (user action): sessions in *done* are cleared from the headline and light; sessions in *blocked* are marked acknowledged — they stay in the list, dimmed and labelled "waiting", but no longer drive headline or light; *working* sessions are untouched. An acknowledgement resets when that session's state changes.

**Light behaviour (owner decision: configurable per state).** Base colours: needs you red `[255,0,0]`, done green `[0,255,0]`, working yellow `[255,180,0]`.

Two user settings: **Max brightness** (default 100%) and **Dimmed brightness** (default 15%). The blink always goes between max brightness and a fixed 15% (owner decision); dimmed brightness only sets the settled level. Each state has one mode:

| Mode | What the light does when this state takes over |
|---|---|
| Blink, then dim | blinks max ↔ 15% 3 times (0.4 s per step, ~2 s), then holds at dimmed brightness |
| Blink, then off | blinks max ↔ 15% 3 times, then gives the light up |
| Dim | holds at dimmed brightness, no blink |
| Off | never lights for this state |

Defaults: needs you = *Blink, then dim*; done = *Blink, then dim*; working = *Dim*.

Rules:
- **Blink announces the newest change; the settled light shows the most urgent state (owner decision).** When a session *enters* a state whose mode blinks, the light blinks that state's colour, even if a more urgent state exists. When the blink ends, the light settles on the most urgent state across all sessions, at that state's settled level. Example: S1 and S2 working (dim yellow) → S1 needs you (blink red, settle dim red) → S2 done (blink green, then back to dim red, because S1 is still waiting).
- A state set to *Off*, or with mode *Blink, then off*, does not hold the settled light; the next most urgent state does (e.g. done set to *Blink, then off* with only working left: blink green, then dim yellow). Acknowledged ("dismissed") needs-you sessions do not hold it either. Only if no state holds it does the light turn off. (My call.)
- A blink is triggered per session transition: a different session entering the same state blinks again (so a second finished session is not missed); the same session re-sending its current state does not. (My call.)
- A newer blink-triggering transition cancels an in-progress blink immediately and starts its own.
- These settings affect only the light. The tray icon and popover always show every state.

### 5.2 Sources

**Claude Code (hooks).** The app installs these hooks into the user's Claude `settings.json` (merge, never overwrite, backup first, refuse if the file does not parse):

| Hook | Matcher | State |
|---|---|---|
| UserPromptSubmit | — | working |
| PostToolUse | `*` | working |
| Notification | `permission_prompt` | blocked |
| Stop, StopFailure | — | done |
| SessionEnd | — | end session |

(No `idle_prompt` hook: in the prototype it re-lit "done" after the user cleared it.)

Each hook forwards Claude's stdin JSON (session id, cwd → project name) plus `HERDR_ENV`/`HERDR_PANE_ID` from its environment to the app, with a 10 s hook timeout and an internal ~300 ms connect timeout. If the app is not reachable it exits 0 silently.

Transport per host (decision: *builder's call on exact framing*, newline-delimited JSON suggested):
- **macOS:** the hook runs the app's own binary in a hook mode (e.g. `…/AI Traffic Lights.app/Contents/MacOS/aitl hook working`), which sends to a Unix socket in the app's Application Support dir. Rust starts in milliseconds; no quoting tricks.
- **Windows native:** same hook mode of the app's `.exe`, sending to a named pipe.
- **WSL:** the hook must not cross into Windows on every tool call (interop process start is slow and `PostToolUse` fires constantly). Instead, the app's WSL relay (below) also listens on a Unix socket inside WSL, and the hook is a tiny script the app writes into the distro (e.g. `~/.config/ai-traffic-lights/hook`, `python3`-based, `nc -U` fallback) that sends one line to it.

**Herdr.** Subscribe via its socket API to `pane.agent_status_changed` (`{pane_id, workspace_id, agent, agent_status: idle|working|blocked|done|unknown}`) and take a snapshot on connect and reconnect (also feeds the ownership rule's pane check). Map `unknown` → ignore, `idle` → end session. Display name from the Herdr workspace/tab (builder to pick the most meaningful label from the API). Reconnect with backoff when Herdr is not running; show "Herdr not running" in the popover footer instead of erroring.
- **macOS:** connect to the socket directly.
- **WSL:** see relay.

**WSL relay (Windows only).** For each WSL distro where a source is enabled, the app runs `wsl.exe -d <distro> -e python3 -c <relay script>` (script shipped inside the app, passed on the command line or stdin; nothing installed). Over the process's stdio the relay (a) proxies Herdr's socket API and (b) forwards lines from the in-distro hook socket. The app supervises it: start with the app, restart with backoff if it exits, stop on quit. `python3` is required in the distro (Herdr's own Claude integration already requires it); if absent, the wizard says so in plain words. A running relay keeps that WSL distro awake; acceptable. **The app never boots a stopped distro:** it polls the list of running distros (e.g. every 30 s) and attaches the relay when a selected one starts. Nothing can be missed this way, since no agent runs in a stopped distro.

### 5.3 Indicators

**Tray / menu bar icon.** Coloured dot at full strength of the headline colour (grey when quiet), drawn per platform: multi-size crisp icons for Windows (16/20/24/32 px), menu-bar-sized art for macOS that sits well next to system icons. Tooltip: headline text.
- **Right click:** native menu, always containing: **Show sessions**, **Dismiss all**, separator, Settings…, Check for updates, Quit.
- **Left click:** configurable in Settings — *Show sessions* (default) or *Dismiss all*.

**Popover ("Show sessions").** Frameless, transparent webview window anchored to the tray icon (`tauri-plugin-positioner`), hides on blur (with a short guard so clicking the tray icon again doesn't close-then-reopen on Windows). Layout C ("headline first"), approved in mockups:
- Hero: large coloured dot + headline + one line of detail.
- List of other sessions: dot, name, state · elapsed. Acknowledged blocked sessions dimmed, "waiting".
- Footer: **Dismiss all** button; light status (e.g. "Luxafor ●", or nothing if no light); settings gear.
- Platform styling: **macOS** — Liquid Glass on macOS 26+ (`window-vibrancy::apply_liquid_glass` or `tauri-plugin-liquid-glass`), standard popover vibrancy on older macOS; rounded ~18 px corners, pill buttons, SF Pro; behaves as a menu-bar panel (no Dock icon, no focus steal, shows over full-screen apps — `tauri-nspanel`). **Windows 11** — Mica/Acrylic (`window-vibrancy`), ~8 px corners, Segoe UI Variable, square-ish buttons; Windows 10 gets a solid fallback. Follow system light/dark mode and accent colour.
- Liquid Glass relies on an undocumented AppKit API: guard with a runtime check, fall back cleanly, and test on each new macOS release.

**Luxafor light.** Via the `hidapi` crate. Luxafor VID/PID `04D8:F372`; colour command `[report-id 0x00, 0x01, 0xFF, R, G, B, 0, 0, 0]` (the prototype proved the leading report-id byte is required on Windows 11; verify macOS in the spike). Hot-plug: rescan periodically / on device-change; the light is optional and its absence is not an error. If the device is held by another process (the Luxafor desktop app does this), show "Your light is in use by another app (e.g. Luxafor). Close it to let AI Traffic Lights use it." The Indicator interface takes an RGB already scaled for brightness, so a new light model is one connector.

### 5.4 Platform services

- **Hook installer/repairer:** per Claude config location found (Windows `%USERPROFILE%\.claude`, macOS `~/.claude`, each WSL distro's `~/.claude` via `\\wsl$\<distro>\…`). Identifies its own hooks by a stable marker in the command so it can update or remove them without touching others. Re-checks on start and offers to repair if they were removed. Removes them on uninstall (Windows uninstaller hook; macOS: "Remove hooks" in Settings, since dragging the app to the Trash runs no code).
- **Autostart:** `tauri-plugin-autostart` (Login Item / LaunchAgent on macOS, Run key on Windows). On by default, toggle in Settings.
- **Single instance:** `tauri-plugin-single-instance`; a second launch opens the popover.
- **Settings store:** one JSON file in the app's config dir, owned by the app (users never edit it).
- **Updates:** `tauri-plugin-updater` with signed updates from GitHub Releases (`latest.json`), built by `tauri-action` in CI. Release flow: bump version, tag, push.
- **Releases:** GitHub Releases on this repo, which stays public for now: installers plus `latest.json` for the updater. If the source repo goes private later, CI moves publishing to a separate public releases repo (e.g. `ai-traffic-lights-releases`), because the updater and downloads can't read a private repo's releases without credentials. Keep the release workflow's target repo a single setting so that switch is one line.
- **Unsigned Windows betas are acceptable** until a code-signing certificate exists (the owner is the only Windows user for now). macOS builds are signed and notarized from the start.
- **Identifier, fixed forever:** short name `aitl`, bundle id `io.github.brunogfranca.aitl`. Every path and marker uses these (hook command marker, socket/pipe names, config and Application Support dirs, WSL hook path, autostart entry, updater identity), so renaming the product later changes only display strings. Decided now because changing these after a public release breaks updates and orphans hooks.
- **Installers:** Windows NSIS per-user installer (no admin) — my call, as it avoids UAC for a tray app; macOS signed + notarized DMG.

## 6. Setup wizard (first run)

1. Welcome: what the app does, in one screen.
2. "Do you use Herdr?" (detect and pre-select: macOS — socket/binary present; Windows — scan WSL distros). If yes: Herdr source on, *and* Claude hooks installed as a backstop for sessions outside Herdr (explain this in one line).
3. Claude Code: detected config locations listed (Windows, macOS, each WSL distro) with checkboxes; install hooks. Explain that nothing else in their settings changes.
4. WSL checks (Windows only, if any distro selected): `python3` present, Herdr socket reachable. Plain-language fixes if not.
5. Light: "Plug in your Luxafor now (optional)" with a test-blink button; skip is fine.
6. Windows only: how to keep the icon visible (screenshot/animation of pinning it in taskbar settings).
7. Done: show the tray icon location.

## 7. Settings

One window with a sidebar and three panes (mockups: https://claude.ai/artifact/6SeGUsiGuWHS1yJh9GJ1DX#settings).

- **General:** Clicking the icon (*Show sessions* / *Dismiss all*; note that right-click always opens the menu) · Start at login · Install updates automatically · version, update status, Check now.
- **Sources:** Herdr on/off with connection status (and which WSL distro on Windows) · Claude Code hooks, one row per location (macOS; or Windows plus each WSL distro) with status *Installed* / *Not installed* / *Needs repair* and the matching Install / Repair / Remove button.
- **Light:** device name, status and Test button · **Max brightness** and **Dimmed brightness** sliders (defaults 100% / 15%) · "What each status does": a mode menu per state (Needs you, Done, Working) with *Blink, then dim* / *Blink, then off* / *Dim* / *Off*. With no light connected the pane says so and disables the controls.

## 8. Delivery plan shape (for the implementation plan)

**Test hardware (owner):** a Mac on current macOS (26, Liquid Glass), a Windows 11 PC with WSL and Herdr, and a Luxafor Flag 2 usable on both. The owner verifies hands-on at checkpoints the plan defines. **Supported:** macOS 26, Windows 11 (incl. WSL2). **Best effort (fallbacks built, not tested):** older macOS (vibrancy fallback), Windows 10 (solid popover fallback), Intel Macs (ship a universal binary).

Spikes first, each answering a risk before the full build:
1. **WSL relay + hook latency:** `wsl.exe` relay to Herdr's socket and an in-distro hook socket; measure hook round-trip under `PostToolUse` load; WSL-not-started behaviour.
2. **Tray popover polish:** positioner, blur handling, `tauri-nspanel`, Liquid Glass + fallbacks, Mica on Windows 11.
3. **Luxafor over `hidapi`:** write path on Windows 11 and macOS (report-id byte), device-busy detection, hot-plug.

Then: core with tests (port the prototype's behaviour cases: blink sequence, interrupted blink, repeat-no-blink, working-stays-dim, plus ownership and dismiss cases) → sources → indicators → platform services → wizard/settings → CI, signing and updater.

Repo: the Tauri app goes in this repo; the current Python prototype moves to `legacy/` and remains the behavioural reference until v1 ships (my call).

## 9. Left to the builder

- Rust crate layout, IPC framing, exact Herdr API calls and display-name choice.
- Icon artwork and exact popover CSS within the approved layout and platform styles.
- TTL and blink timing tuning within the stated defaults.
- Choice between `window-vibrancy`'s Liquid Glass function and the dedicated plugin.
- Frontend framework for the webview screens (keep it light; plain TS or a small framework).

## 10. Calls made without the owner (check these)

- NSIS per-user installer on Windows; DMG on macOS.
- Notifications/sounds out of v1.
- Dropping the `error` state.
- WSL hook as a small script written into the distro (the only file the app writes inside WSL besides hook entries in `settings.json`).
- Python prototype moves to `legacy/`.
- Working TTL kept for hook-based sources only (crash cleanup); Herdr state is authoritative.
- A state that is off, or set to *Blink, then off*, and dismissed needs-you sessions, don't hold the settled light; the next most urgent state does.
- Blink triggers per session transition, so a second session entering the same state blinks again.
- Release target repo kept as one setting, so moving to a separate public releases repo is trivial if the source goes private.
- Permanent internal identifier `aitl` / `io.github.brunogfranca.aitl`, independent of the final product name.
- The app attaches to WSL distros only when they are already running; it never starts one.
