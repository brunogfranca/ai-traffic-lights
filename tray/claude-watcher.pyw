"""Claude Watcher: vibesignal tray icon.

A notification-area dot that mirrors the colour last applied to the light.
Left-click turns the light off and clears all sessions (the same as
`vibesignal off`). Right-click: Lights off, Show panel, Quit.

Blinking: "working" is already dim in vibesignal's palette and is left alone.
Any other new colour (done, blocked, error) arrives at full brightness from the
hook; this tray then blinks it dim/bright BLINKS times, BLINK_SECONDS per step,
and leaves it at DIM_FACTOR. A colour change is identified by the mtime of
vibesignal's last_color.json (hooks rewrite it only when the colour changes),
and every step runs under vibesignal's own lock after re-checking that file, so
a newer event stops the sequence and is never overwritten by an old step.

Run with vibesignal's own pythonw so it shares the patched busylight-core:
  %APPDATA%\\uv\\tools\\vibesignal\\Scripts\\pythonw.exe claude-watcher.pyw
"""

from __future__ import annotations

import ctypes
import subprocess
import sys
import time
from pathlib import Path

import pystray
from PIL import Image, ImageDraw

from vibesignal import light, lock, resolve, store

POLL_SECONDS = 0.2
BLINKS = 3
BLINK_SECONDS = 0.4
DIM_FACTOR = 0.15
OFF_RGB = (110, 110, 110)
TOOLTIP_MAX = 127  # Windows truncates tray tooltips at 128 chars


def _single_instance() -> bool:
    """Hold a named mutex; False if another tray is already running."""
    kernel32 = ctypes.windll.kernel32
    kernel32.CreateMutexW(None, False, "Local\\claude-watcher-tray")
    return kernel32.GetLastError() != 183  # ERROR_ALREADY_EXISTS


def _icon_image(rgb: list | None) -> Image.Image:
    img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    # show dim colours at full strength so the dot stays readable
    peak = max(rgb) if rgb else 0
    fill = tuple(round(c * 255 / peak) for c in rgb) if peak else OFF_RGB
    draw.ellipse((6, 6, 58, 58), fill=fill, outline=(30, 30, 30), width=3)
    return img


def _tooltip() -> str:
    rows = resolve.resolve_per_session()
    if not rows:
        text = "Claude Watcher: no active sessions"
    else:
        text = "Claude Watcher\n" + "\n".join(f"{r['project']}: {r['state']}" for r in rows)
    return text[:TOOLTIP_MAX]


def lights_off(icon, _item=None) -> None:
    # Mirrors `vibesignal off`: clear every session, force the device off,
    # cache None only if the device accepted the write.
    with lock.file_lock(store.lock_path()):
        store.clear()
        if light.set_color(None):
            store.set_last_color(None)
    _refresh(icon)


def show_panel(_icon, _item=None) -> None:
    pythonw = Path(sys.executable).with_name("pythonw.exe")
    subprocess.Popen([str(pythonw), "-m", "vibesignal", "widget"],
                     creationflags=subprocess.DETACHED_PROCESS)


def quit_tray(icon, _item=None) -> None:
    icon.stop()


_last_shown: list = [object(), None]  # [colour, tooltip] currently displayed


def _refresh(icon) -> None:
    color = store.get_last_color()
    tip = _tooltip()
    if color != _last_shown[0]:
        icon.icon = _icon_image(color)
        _last_shown[0] = color
    if tip != _last_shown[1]:
        icon.title = tip
        _last_shown[1] = tip


def _color_stamp() -> int | None:
    """mtime of last_color.json: changes on every colour a hook applies."""
    try:
        return store._last_color_path().stat().st_mtime_ns
    except OSError:
        return None


_handled_stamp: list = [None]  # stamp of the colour already blinked


def _step(stamp: int, color: list, rgb: list) -> bool:
    """Send rgb unless a hook applied a newer colour; False means stop."""
    with lock.file_lock(store.lock_path()):
        if _color_stamp() != stamp or store.get_last_color() != color:
            return False
        light.set_color(rgb)
    return True


def _maybe_blink() -> None:
    stamp = _color_stamp()
    if stamp is None or stamp == _handled_stamp[0]:
        return
    _handled_stamp[0] = stamp  # an aborted run is superseded by a newer stamp
    color = store.get_last_color()
    if color is None or color == resolve.COLORS[resolve.State.WORKING]:
        return  # off, or the always-dim working colour
    dim = [round(c * DIM_FACTOR) for c in color]
    start = stamp / 1e9
    if time.time() - start > 2 * BLINKS * BLINK_SECONDS + 1:
        _step(stamp, color, dim)  # missed it (tray just started): settle dim
        return
    # the hook already showed bright: dim, bright, dim, bright, dim
    # last_color keeps the full colour, so a repeat of the same state stays dim
    for i in range(2 * BLINKS - 1):
        delay = start + BLINK_SECONDS * (i + 1) - time.time()
        if delay > 0:
            time.sleep(delay)
        if not _step(stamp, color, dim if i % 2 == 0 else color):
            return


def _poll(icon) -> None:
    icon.visible = True
    while icon.visible:
        try:
            _refresh(icon)
            _maybe_blink()
        except Exception:
            pass  # a transient read error must not kill the tray
        time.sleep(POLL_SECONDS)


def main() -> int:
    if not _single_instance():
        return 0
    menu = pystray.Menu(
        pystray.MenuItem("Lights off", lights_off, default=True),
        pystray.MenuItem("Show panel", show_panel),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("Quit", quit_tray),
    )
    icon = pystray.Icon("Claude Watcher", _icon_image(store.get_last_color()),
                        "Claude Watcher", menu)
    icon.run(setup=_poll)  # pystray runs setup in its own thread
    return 0


if __name__ == "__main__":
    sys.exit(main())
