#!/bin/sh
# AI Traffic Lights hook, installed by the app. Sends one line to the app's relay.
# Always exits 0: a missing or broken app must never affect Claude Code.
# Claude's hook input goes to python on stdin (it can be large: tool output).
state="$1"
sock="$HOME/.cache/aitl/hook.sock"
if [ ! -S "$sock" ] || ! command -v python3 >/dev/null 2>&1; then
  cat >/dev/null
  exit 0
fi
python3 -c '
import json, os, socket, sys
try:
    body = json.load(sys.stdin)
except ValueError:
    body = {}
if not isinstance(body, dict):
    body = {}
line = json.dumps({"v": 1, "state": sys.argv[2], "session_id": body.get("session_id") or "",
                   "cwd": body.get("cwd") or "", "herdr_pane": os.environ.get("HERDR_PANE_ID") or None,
                   "hc_terminal": os.environ.get("HC_TERMINAL_ID") or None})
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(0.3)
s.connect(sys.argv[1])
s.sendall((line + "\n").encode())
' "$sock" "$state" 2>/dev/null
exit 0
