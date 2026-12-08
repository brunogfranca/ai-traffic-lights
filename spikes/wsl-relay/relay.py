# Throwaway spike relay. Runs INSIDE WSL, fed to `python3 -` on stdin by the
# Windows host, so nothing is installed. Stdlib only.
#  - listens on ~/.cache/aitl-spike/hook.sock; each line a hook writes -> stdout "hook <line>"
#  - connects to Herdr's API socket; prints replies/events as "herdr <json>"
#  - stdin commands from the host: "snapshot" -> agent.list, "quit"
import json, os, socket, sys, threading, time

CACHE = os.path.expanduser("~/.cache/aitl-spike")
HOOK_SOCK = os.path.join(CACHE, "hook.sock")
HERDR_SOCK = os.environ.get("HERDR_SOCKET_PATH") or os.path.expanduser("~/.config/herdr/herdr.sock")
out_lock = threading.Lock()


def emit(prefix, text):
    with out_lock:
        sys.stdout.write(f"{prefix} {text}\n")
        sys.stdout.flush()


def hook_listener():
    os.makedirs(CACHE, exist_ok=True)
    if os.path.exists(HOOK_SOCK):
        os.unlink(HOOK_SOCK)
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(HOOK_SOCK)
    srv.listen(64)
    emit("info", f"hook socket {HOOK_SOCK}")
    while True:
        conn, _ = srv.accept()
        threading.Thread(target=read_hook, args=(conn,), daemon=True).start()


def read_hook(conn):
    with conn:
        for line in conn.makefile("r", encoding="utf-8"):
            if line.strip():
                emit("hook", line.strip())


_ids = iter(range(1, 10**9))


def herdr_call(method, params, stream=False):
    """One connection per call; streaming calls keep printing until closed."""
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(HERDR_SOCK)
    except OSError as e:
        emit("herdr-error", f"{method}: {e}")
        return
    req = {"id": str(next(_ids)), "method": method, "params": params}
    s.sendall((json.dumps(req) + "\n").encode())
    for line in s.makefile("r", encoding="utf-8"):
        emit("herdr", line.strip())
        if not stream:
            break
    s.close()


def subscribe_all():
    """Global pane lifecycle stream + one status stream per agent pane (pane_id is required)."""
    threading.Thread(target=herdr_call, args=("events.subscribe", {"subscriptions": [
        {"type": "pane.created"}, {"type": "pane.closed"}, {"type": "pane.agent_detected"}]}, True), daemon=True).start()
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(HERDR_SOCK)
        s.sendall((json.dumps({"id": "list", "method": "agent.list", "params": {}}) + "\n").encode())
        reply = json.loads(s.makefile("r", encoding="utf-8").readline())
        s.close()
    except (OSError, ValueError) as e:
        emit("herdr-error", f"agent.list: {e}")
        return
    emit("snapshot", json.dumps(reply))
    panes = [a.get("pane_id") for a in (reply.get("result") or {}).get("agents", []) if a.get("pane_id")]
    for p in panes:
        threading.Thread(target=herdr_call, args=("events.subscribe", {"subscriptions": [
            {"type": "pane.agent_status_changed", "pane_id": p}]}, True), daemon=True).start()
    emit("info", f"subscribed to {len(panes)} pane(s): {panes}")


threading.Thread(target=hook_listener, daemon=True).start()
emit("info", f"herdr socket {HERDR_SOCK} exists={os.path.exists(HERDR_SOCK)}")
subscribe_all()
for cmd in sys.stdin:
    cmd = cmd.strip()
    if cmd.startswith("ack "):
        # Round trip on one clock: hook stamp (WSL) -> host -> back here (WSL).
        emit("rtt", f"{(time.time_ns() - int(cmd[4:])) / 1e6:.1f} ms")
    elif cmd == "snapshot":
        herdr_call("agent.list", {})
    elif cmd == "resubscribe":
        subscribe_all()
    elif cmd == "quit":
        break
