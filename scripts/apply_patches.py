"""Apply the two local patches to vibesignal's uv tool environment.

Run with vibesignal's own python so it finds the right site-packages:
    %APPDATA%\\uv\\tools\\vibesignal\\Scripts\\python.exe scripts\\apply_patches.py

Idempotent: safe to re-run, e.g. after `uv tool upgrade vibesignal` wipes them.
Tested against vibesignal 0.1.2 and busylight-core 2.4.0.
"""

from __future__ import annotations

import re
import shutil
import sys
from pathlib import Path

import busylight_core.light
import vibesignal.resolve

# 1. busylight-core: hidapi on Windows needs a leading 0x00 report-id byte.
#    Upstream only adds it for "Windows_10", so on Windows 11 the Flag
#    silently ignores every command.
LIGHT_OLD = 'case "Windows_10":'
LIGHT_NEW = 'case "Windows_10" | "Windows_11":  # local patch: hidapi on Windows needs the report-id byte'

# 2. vibesignal: custom colours. Working is pre-dimmed (15% of [255, 180, 0]);
#    the tray blinks the others and then dims them.
COLORS_BLOCK = '''COLORS: dict[str, list | None] = {
    State.WORKING: [38, 27, 0],    # dim yellow, 15% of [255, 180, 0] (local patch: custom colours for the Flag 2)
    State.BLOCKED: [255, 0, 0],    # red (needs you now)
    State.DONE: [0, 255, 0],       # green
    State.ERROR: [147, 51, 234],   # violet (manual failure, distinct from blocked)
    State.IDLE: None,              # off
}'''
COLORS_RE = re.compile(r"COLORS: dict\[str, list \| None\] = \{.*?\n\}", re.S)


def _clear_pycache(path: Path) -> None:
    cache = path.parent / "__pycache__"
    for pyc in cache.glob(f"{path.stem}.*.pyc"):
        pyc.unlink(missing_ok=True)


def patch_light() -> str:
    path = Path(busylight_core.light.__file__)
    text = path.read_text(encoding="utf-8")
    if LIGHT_NEW in text:
        return f"already patched: {path}"
    if text.count(LIGHT_OLD) != 1:
        sys.exit(f"cannot patch {path}: expected one '{LIGHT_OLD}' line")
    shutil.copy2(path, path.with_suffix(".py.orig"))
    path.write_text(text.replace(LIGHT_OLD, LIGHT_NEW), encoding="utf-8")
    _clear_pycache(path)
    return f"patched: {path}"


def patch_colors() -> str:
    path = Path(vibesignal.resolve.__file__)
    text = path.read_text(encoding="utf-8")
    if COLORS_BLOCK in text:
        return f"already patched: {path}"
    new, n = COLORS_RE.subn(lambda _m: COLORS_BLOCK, text)
    if n != 1:
        sys.exit(f"cannot patch {path}: COLORS block not found")
    shutil.copy2(path, path.with_suffix(".py.orig"))
    path.write_text(new, encoding="utf-8")
    _clear_pycache(path)
    return f"patched: {path}"


if __name__ == "__main__":
    print(patch_light())
    print(patch_colors())
