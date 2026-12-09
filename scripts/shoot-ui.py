#!/usr/bin/env python3
"""Screenshot an app page (popover, settings, wizard) with sample data.

    python3 scripts/shoot-ui.py popover --state busy --os win
    python3 scripts/shoot-ui.py popover --state quiet --light NotConnected --os mac
    python3 scripts/shoot-ui.py settings --pane light --light NotConnected
    python3 scripts/shoot-ui.py wizard --step 3
    python3 scripts/shoot-ui.py all                 # a standard set of every page

The pages read window.__TAURI__; this script stands in for it with sample data,
serves a copy of app/ui on localhost and renders it in a headless Chromium browser:
Windows Edge when run inside WSL (real Segoe UI), otherwise Chrome/Edge/Chromium
(or $SHOOT_BROWSER). A colourful backdrop stands in for the desktop so translucency
reads; the real OS glass, title bar and macOS panel can't be shown. Prints the PNG paths.
"""
import argparse
import functools
import http.server
import json
import os
import pathlib
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI = ROOT / "app" / "ui"
MIN = 60_000

WALLPAPER = ("html{min-height:100%;background:radial-gradient(circle at 18% 22%,#ff7a59 0,rgba(255,122,89,0) 260px),"
             "radial-gradient(circle at 82% 30%,#7b5cff 0,rgba(123,92,255,0) 300px),"
             "radial-gradient(circle at 60% 88%,#00b3a4 0,rgba(0,179,164,0) 280px),#2b3a67}")


def row(name, status, ago_min, ack=False):
    return {"key": {"source": "Claude", "id": name}, "name": name, "agent": "claude", "status": status,
            "since_ago_min": ago_min, "acknowledged": ack}


# Popover headline + rows (since_ms is filled in the page from since_ago_min).
STATES = {
    "busy": {"headline": {"NeedsYou": {"name": "api-server"}},
             "rows": [row("api-server", "Blocked", 0), row("web-app", "Working", 3), row("docs-site", "Done", 12),
                      row("infra", "Blocked", 60, ack=True)]},
    "yourmove": {"headline": {"YourMove": {"name": "docs-site"}}, "rows": [row("docs-site", "Done", 0)]},
    "working": {"headline": {"AllWorking": {"count": 2}}, "rows": [row("web-app", "Working", 3), row("infra", "Working", 9)]},
    "quiet": {"headline": "AllQuiet", "rows": []},
}

SETTINGS = {"version": 1, "left_click": "ShowSessions", "start_at_login": True, "auto_update": True, "wizard_done": True,
            "hooks_wanted": ["native"],
            "sources": {"herdr_app": True, "herdr_app_machines": "All", "herdr_cli": False, "wsl_distros": ["Ubuntu"]},
            "light": {"max_pct": 100, "dimmed_pct": 15, "blocked": "BlinkThenDim", "done": "BlinkThenDim", "working": "Dim"},
            "sound": {"blocked": {"sound": "Pulse", "volume": 80, "muted": False}, "done": {"sound": "Chime", "volume": 50, "muted": False}}}

PAGES = {  # page -> (html file, viewport width, height)
    "popover": ("index.html", 600, 420),
    "settings": ("settings.html", 860, 560),
    "wizard": ("wizard.html", 640, 480),
}


def mock_script(args):
    state = STATES[args.state]
    responses = {
        "os_style": args.os,
        "light_status": args.light,
        "get_settings": SETTINGS,
        "get_version": "0.1.0",
        "update_status": {"state": "UpToDate"},
        "hook_rows": [{"id": "native", "label": "Windows" if args.os != "mac" else "macOS", "status": "Installed"},
                      {"id": "wsl:Ubuntu", "label": "WSL: Ubuntu", "status": "NeedsRepair"},
                      {"id": "wsl:Debian", "label": "WSL: Debian", "status": "NotRunning"}] if args.os != "mac"
                     else [{"id": "native", "label": "macOS", "status": "Installed"}],
        "wsl_distros": [{"name": "Ubuntu", "running": True}, {"name": "Debian", "running": False}] if args.os != "mac" else [],
        "detect_env": {"os": "macos" if args.os == "mac" else "windows", "herdr_app": True, "herdr_cli": False,
                       "herdr_cli_where": None,
                       "wsl": [] if args.os == "mac" else [{"name": "Ubuntu", "running": True, "python3": True, "herdr": False},
                                                           {"name": "Debian", "running": True, "python3": False, "herdr": False}]},
    }
    return f"""<style>{WALLPAPER}{'.pop{width:320px}' if args.page == 'popover' else ''}</style>
<script>
const R = {json.dumps(responses)};
const now = Date.now();
const state = {json.dumps(state)};
state.rows = state.rows.map((r) => ({{ ...r, since_ms: now - r.since_ago_min * {MIN} }}));
R.current_view = {{ view: state, light_status: R.light_status }};
window.__TAURI__ = {{
  core: {{ invoke: async (c) => structuredClone(R[c] ?? null) }},
  event: {{ listen: async () => () => {{}} }},
}};
// Drive to the requested wizard step / settings pane once the page has drawn.
setTimeout(() => {{
  for (let i = 1; i < {args.step}; i++) document.getElementById("next")?.click();
  const pane = {json.dumps(args.pane)};
  if (pane) document.querySelector(`[data-pane=${{pane}}]`)?.click();
}}, 400);
</script>
"""


def find_browser():
    """(command list prefix, is_windows_browser)"""
    if os.environ.get("SHOOT_BROWSER"):
        return [os.environ["SHOOT_BROWSER"]], False
    if "microsoft" in pathlib.Path("/proc/version").read_text(errors="ignore").lower() if pathlib.Path("/proc/version").exists() else False:
        for p in ["/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
                  "/mnt/c/Program Files/Microsoft/Edge/Application/msedge.exe"]:
            if os.path.exists(p):
                return [p], True
    for p in ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
              "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
              "/Applications/Chromium.app/Contents/MacOS/Chromium"]:
        if os.path.exists(p):
            return [p], False
    for name in ["google-chrome", "chromium", "chromium-browser", "microsoft-edge"]:
        if shutil.which(name):
            return [shutil.which(name)], False
    sys.exit("No Chromium browser found. Install Chrome/Edge or set SHOOT_BROWSER to its path.")


def winpath(p):
    return subprocess.run(["wslpath", "-w", str(p)], capture_output=True, text=True, check=True).stdout.strip()


@functools.lru_cache(maxsize=None)
def win_temp():
    # Full path: WSL may be set up without Windows folders on PATH.
    out = subprocess.run(["/mnt/c/Windows/System32/cmd.exe", "/c", "echo %TEMP%"], capture_output=True, text=True, cwd="/mnt/c").stdout
    return out.strip().splitlines()[-1].strip()


def shoot(args, site, port, out_dir, browser, is_win):
    html, w, h = PAGES[args.page]
    name = {"popover": f"popover-{args.state}-{args.os}-{args.light}", "settings": f"settings-{args.pane}-{args.os}-{args.light}",
            "wizard": f"wizard-step{args.step}-{args.os}"}[args.page]
    page = site / f"shot-{name}.html"
    src = (site / html).read_text(encoding="utf-8")
    page.write_text(src.replace('<script type="module"', mock_script(args) + '<script type="module"', 1), encoding="utf-8")
    png = out_dir / f"{name}.png"
    # A fresh browser profile per attempt: a previous headless browser that is still
    # closing keeps its profile locked, and a new one would hand off to it and exit.
    for attempt in range(3):
        if attempt:
            time.sleep(2)  # let the previous headless browser finish closing
        tag = f"aitl-shoot-{os.getpid()}-{name}-{attempt}"
        profile = (win_temp() + "\\" + tag) if is_win else str(out_dir / ".profiles" / tag)
        cmd = browser + ["--headless=new", "--disable-gpu", "--hide-scrollbars", f"--force-device-scale-factor={args.scale}",
                         f"--window-size={w},{h}", "--virtual-time-budget=4000", f"--user-data-dir={profile}",
                         f"--screenshot={winpath(png) if is_win else png}", f"http://127.0.0.1:{port}/{page.name}"]
        subprocess.run(cmd, capture_output=True, timeout=120)
        local = subprocess.run(["wslpath", "-u", profile], capture_output=True, text=True).stdout.strip() if is_win else profile
        shutil.rmtree(local, ignore_errors=True)  # throwaway browser profile
        if png.exists():
            print(png)
            return
    sys.exit(f"Browser didn't write {png}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("page", choices=[*PAGES, "all"])
    ap.add_argument("--state", choices=STATES, default="busy", help="popover state")
    ap.add_argument("--pane", choices=["general", "light", "sources"], default="general", help="settings pane")
    ap.add_argument("--step", type=int, default=1, help="wizard step, 1-based")
    ap.add_argument("--os", choices=["win", "mac", "win10"], default="win", help="data-os the page gets")
    ap.add_argument("--light", choices=["Connected", "NotConnected", "AlsoControlledByLuxaforApp"], default="Connected")
    ap.add_argument("--scale", type=int, default=2)
    ap.add_argument("--out", default=None, help="output folder (default: a new temp folder)")
    args = ap.parse_args()

    out_dir = pathlib.Path(args.out or tempfile.mkdtemp(prefix="aitl-shots-")).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    site = pathlib.Path(tempfile.mkdtemp(prefix="aitl-site-"))
    shutil.copytree(UI, site, dirs_exist_ok=True)
    browser, is_win = find_browser()

    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a):
            pass

    handler = functools.partial(Quiet, directory=str(site))
    with socketserver.ThreadingTCPServer(("127.0.0.1", 0), handler) as srv:
        port = srv.server_address[1]
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        if args.page == "all":
            runs = [("popover", dict(state=s)) for s in ["busy", "yourmove", "quiet"]]
            runs += [("settings", dict(pane=p)) for p in ["general", "light", "sources"]]
            runs += [("wizard", dict(step=i)) for i in range(1, 8 if args.os != "mac" else 6)]
            for page, extra in runs:
                shoot(argparse.Namespace(**{**vars(args), "page": page, **extra}), site, port, out_dir, browser, is_win)
        else:
            shoot(args, site, port, out_dir, browser, is_win)
        srv.shutdown()
    shutil.rmtree(site, ignore_errors=True)


if __name__ == "__main__":
    main()
