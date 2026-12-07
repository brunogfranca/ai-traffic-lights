#!/bin/sh
# Throwaway spike hook: forwards Claude's stdin JSON plus HERDR_PANE_ID and a
# send timestamp (ns) to the relay socket as one line. Always exits 0.
sock="$HOME/.cache/aitl-spike/hook.sock"
input=$(cat)
ts=$(date +%s%N)
if command -v python3 >/dev/null 2>&1; then
  AITL_IN="$input" AITL_TS="$ts" python3 - "$sock" <<'PY' 2>/dev/null
import json, os, socket, sys
try:
    body = json.loads(os.environ.get("AITL_IN") or "{}")
except ValueError:
    body = {}
line = json.dumps({"ts_ns": int(os.environ["AITL_TS"]), "pane": os.environ.get("HERDR_PANE_ID"),
                   "event": body.get("hook_event_name"), "session": body.get("session_id")})
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(0.3)
s.connect(sys.argv[1])
s.sendall((line + "\n").encode())
PY
else
  printf '{"ts_ns":%s,"pane":"%s"}\n' "$ts" "$HERDR_PANE_ID" | nc -U -q0 "$sock" 2>/dev/null
fi
exit 0
