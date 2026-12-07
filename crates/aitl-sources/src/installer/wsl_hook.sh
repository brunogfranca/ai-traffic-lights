#!/bin/sh
# AI Traffic Lights hook, installed by the app. Sends one line to the app's relay.
# Always exits 0: a missing or broken app must never affect Claude Code.
state="$1"
sock="$HOME/.cache/aitl/hook.sock"
input=$(cat)
[ -S "$sock" ] || exit 0
command -v python3 >/dev/null 2>&1 || exit 0
AITL_STATE="$state" AITL_IN="$input" python3 - "$sock" <<'PY' 2>/dev/null
import json, os, socket, sys
try:
    body = json.loads(os.environ.get("AITL_IN") or "{}")
except ValueError:
    body = {}
line = json.dumps({"v": 1, "state": os.environ.get("AITL_STATE", ""),
                   "session_id": body.get("session_id") or "", "cwd": body.get("cwd") or "",
                   "herdr_pane": os.environ.get("HERDR_PANE_ID") or None})
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(0.3)
s.connect(sys.argv[1])
s.sendall((line + "\n").encode())
PY
exit 0
