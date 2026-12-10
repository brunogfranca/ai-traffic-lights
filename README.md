# Tally Light

(Formerly "AI Traffic Lights". The repo, the binary `aitl` and the app identifier keep the old short name.)

The Python prototype now lives in `legacy/`; the cross-platform app is being built in `crates/`.

A Luxafor Flag 2 that shows what Claude Code is doing, from Windows and WSL.

| Light | Meaning |
|---|---|
| Dim yellow | Claude is working |
| Red, blinks 3×, then dim | Claude needs you (permission prompt) |
| Green, blinks 3×, then dim | Claude finished, your move |
| Off | No active sessions, or you clicked the tray icon |

With several sessions open, the most urgent one wins: blocked > done > working.

It is built on [vibesignal](https://pypi.org/project/vibesignal/), installed natively on Windows. Claude Code hooks call `vibesignal.exe`, which also works from WSL through interop, so nothing is installed inside WSL and the USB device stays on Windows (no usbipd).

## What's here

```
legacy/tray/claude-watcher.pyw          tray icon "Claude Watcher": mirrors the light, blinks/dims, click = lights off
legacy/scripts/install.ps1              one-shot Windows install (uv, vibesignal, patches, tray, autostart)
legacy/scripts/apply_patches.py         the two local patches; idempotent, re-run after any vibesignal upgrade
legacy/scripts/restart-tray.ps1         restart Claude Watcher
legacy/scripts/merge_wsl_hooks.py       merge hooks into WSL's ~/.claude/settings.json (with backup)
legacy/hooks/*.example.json             reference hook configs for WSL and Windows
```

## Install

1. Plug in the Flag 2 and **close the Luxafor app**: it holds the device and vibesignal can't write to it.
2. In Windows PowerShell, from the repo folder:
   ```powershell
   powershell -ExecutionPolicy Bypass -File legacy\scripts\install.ps1
   ```
3. Hooks for Claude Code on **Windows**: run `vibesignal install-hooks`, then remove its `idle_prompt` Notification hook from `%USERPROFILE%\.claude\settings.json` (it re-lights green after you clear the light). See `legacy/hooks/windows-settings.example.json`.
4. Hooks for Claude Code in **WSL**:
   ```bash
   python3 legacy/scripts/merge_wsl_hooks.py --dry-run   # preview
   python3 legacy/scripts/merge_wsl_hooks.py
   ```
   It keeps your other settings, skips hooks already present, backs up to `settings.json.bak-vibesignal`, and refuses to touch a file that isn't valid JSON.

Hooks hot-reload; no Claude Code restart needed.

## The local patches

`legacy/scripts/apply_patches.py` edits two files inside vibesignal's uv environment (`%APPDATA%\uv\tools\vibesignal`). `uv tool upgrade` or a reinstall wipes both, so re-run it afterwards:

```powershell
& "$env:APPDATA\uv\tools\vibesignal\Scripts\python.exe" legacy\scripts\apply_patches.py
```

1. **busylight-core `light.py`:** on Windows, hidapi needs a leading `0x00` report-ID byte. Upstream only adds it for `Windows_10`, so on Windows 11 every write "succeeds" and the Flag ignores it. The patch adds `Windows_11`.
2. **vibesignal `resolve.py`:** the colours. Working `[38, 27, 0]` (15% of `[255, 180, 0]`, already dim), blocked `[255, 0, 0]`, done `[0, 255, 0]`, error `[147, 51, 234]`.

Tested with vibesignal 0.1.2, busylight-core 2.4.0 and Python 3.13. vibesignal is pinned to Python 3.13 because hidapi has no prebuilt wheel for newer versions.

## Claude Watcher (tray)

- Left-click: lights off and clear all sessions (same as `vibesignal off`).
- Right-click: Lights off, Show panel, Quit.
- The dot shows the current colour; the tooltip lists sessions and their states.
- Blinking: a new red/green/violet arrives bright from the hook; the tray blinks it dim/bright for ~2 s and leaves it at 15%. Each step re-checks under vibesignal's lock, so a newer event is never overwritten by an old blink. Without the tray running, colours just stay bright.
- Tune at the top of `claude-watcher.pyw`: `BLINKS`, `BLINK_SECONDS`, `DIM_FACTOR`. Copy it to `%USERPROFILE%\.vibesignal\` and run `legacy\scripts\restart-tray.ps1`.
- To keep it always visible in Windows 11: Settings → Personalization → Taskbar → Other system tray icons → Claude Watcher on.

## Limitations

- Claude Code only, in a terminal or the Claude app's Code tab. Claude app chats (including Cowork) run on Anthropic's servers, so they can't drive the light.
- "Done" expires after 90 s, "working" after 10 min of silence, "blocked" after 8 h.
