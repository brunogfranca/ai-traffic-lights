#!/usr/bin/env python3
"""Merge the vibesignal hooks into WSL's ~/.claude/settings.json.

Run from WSL after scripts/install.ps1 has installed vibesignal on Windows:
    python3 scripts/merge_wsl_hooks.py [--dry-run]

Calls the Windows vibesignal.exe through WSL interop, so nothing is installed
inside WSL. Keeps every existing setting and hook, skips hooks already present,
and writes a .bak-vibesignal backup first. Stops if settings.json is not JSON.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

SETTINGS = Path.home() / ".claude" / "settings.json"


def windows_exe() -> str:
    # cmd.exe can drop off WSL's PATH; fall back to its fixed location
    cmd = shutil.which("cmd.exe") or "/mnt/c/Windows/System32/cmd.exe"
    profile = subprocess.run([cmd, "/c", "echo %USERPROFILE%"], capture_output=True,
                             text=True, cwd="/mnt/c").stdout.strip()
    path = subprocess.run(["wslpath", "-u", profile], capture_output=True, text=True).stdout.strip()
    exe = f"{path}/.local/bin/vibesignal.exe"
    if not Path(exe).exists():
        sys.exit(f"{exe} not found: run scripts/install.ps1 on Windows first")
    return exe


def wanted(exe: str) -> dict[str, list[dict]]:
    def cmd(args: str) -> dict:
        return {"type": "command", "command": f"{exe} {args} --quiet", "timeout": 10}

    ev = lambda s: cmd(f"event --agent claude --state {s}")  # noqa: E731
    return {
        "UserPromptSubmit": [{"hooks": [ev("working")]}],
        "PostToolUse": [{"matcher": "*", "hooks": [ev("working")]}],
        "Notification": [{"matcher": "permission_prompt", "hooks": [ev("blocked")]}],
        "Stop": [{"hooks": [ev("done")]}],
        "StopFailure": [{"hooks": [ev("done")]}],
        "SessionEnd": [{"hooks": [cmd("end --agent claude")]}],
    }


def main() -> None:
    dry = "--dry-run" in sys.argv
    exe = windows_exe()
    settings = {}
    if SETTINGS.exists():
        try:
            settings = json.loads(SETTINGS.read_text())
        except json.JSONDecodeError as err:
            sys.exit(f"{SETTINGS} is not valid JSON ({err}); fix it first, nothing changed")
    hooks = settings.setdefault("hooks", {})
    added = []
    for event, groups in wanted(exe).items():
        existing = hooks.setdefault(event, [])
        present = {h.get("command") for g in existing for h in g.get("hooks", [])}
        for group in groups:
            if group["hooks"][0]["command"] not in present:
                existing.append(group)
                added.append(event)
    if not added:
        print("all vibesignal hooks already present; nothing changed")
        return
    out = json.dumps(settings, indent=2) + "\n"
    if dry:
        print(out)
        return
    if SETTINGS.exists():
        shutil.copy2(SETTINGS, SETTINGS.with_name("settings.json.bak-vibesignal"))
    SETTINGS.parent.mkdir(parents=True, exist_ok=True)
    SETTINGS.write_text(out)
    print(f"added hooks for: {', '.join(added)}")


if __name__ == "__main__":
    main()
