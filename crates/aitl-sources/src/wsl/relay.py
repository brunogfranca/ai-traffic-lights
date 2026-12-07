# AI Traffic Lights relay. Runs INSIDE a WSL distro, started by the Windows app
# through wsl.exe (the script travels base64-encoded; nothing is installed).
# One JSON object per line on stdin/stdout:
#   host -> relay: {"op":"open","c":N}  {"op":"line","c":N,"data":"..."}  {"op":"close","c":N}
#   relay -> host: {"op":"hello","v":1} {"op":"opened","c":N} {"op":"open_failed","c":N,"error":"..."}
#                  {"op":"line","c":N,"data":"..."} {"op":"closed","c":N} {"op":"hook","data":"..."} {"op":"log","msg":"..."}
# Exits when stdin closes (the host is gone). Stdlib only.
import fcntl, json, os, socket, sys, threading

HOME = os.path.expanduser("~")
CACHE = os.path.join(HOME, ".cache", "aitl")
HOOK_SOCK = os.path.join(CACHE, "hook.sock")
LOCK = os.path.join(CACHE, "relay.lock")
HERDR = os.environ.get("HERDR_SOCKET_PATH") or os.path.join(HOME, ".config", "herdr", "herdr.sock")
MAX_LINE = 64 * 1024

out_lock = threading.Lock()
conns = {}
conns_lock = threading.Lock()


def emit(obj):
    data = json.dumps(obj) + "\n"
    with out_lock:
        try:
            sys.stdout.write(data)
            sys.stdout.flush()
        except (BrokenPipeError, ValueError):
            os._exit(0)


def lines_of(sock):
    """Yields complete lines; drops lines longer than MAX_LINE."""
    buf, skipping = b"", False
    while True:
        try:
            chunk = sock.recv(65536)
        except OSError:
            return
        if not chunk:
            return
        buf += chunk
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            if skipping:
                skipping = False
                continue
            if len(line) <= MAX_LINE:
                yield line.decode("utf-8", "replace")
        if len(buf) > MAX_LINE:
            buf, skipping = b"", True


def bind_hook_socket():
    try:
        os.unlink(HOOK_SOCK)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(HOOK_SOCK)
    srv.listen(128)
    return srv


def hook_listener(srv):
    while True:
        conn, _ = srv.accept()
        threading.Thread(target=read_hook, args=(conn,), daemon=True).start()


def read_hook(conn):
    with conn:
        for line in lines_of(conn):
            if line.strip():
                emit({"op": "hook", "data": line})


def herdr_reader(c, sock):
    for line in lines_of(sock):
        emit({"op": "line", "c": c, "data": line})
    with conns_lock:
        conns.pop(c, None)
    emit({"op": "closed", "c": c})


def handle(msg):
    op, c = msg.get("op"), msg.get("c")
    if op == "open" and isinstance(c, int):
        target = HERDR
        if msg.get("target") == "hc":  # the Herdr app's herdr-core in this distro
            runtime = os.environ.get("XDG_RUNTIME_DIR") or "/run/user/%d" % os.getuid()
            target = os.path.join(runtime, "herdr-core", "default.sock")
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.connect(target)
        except OSError as e:
            emit({"op": "open_failed", "c": c, "error": str(e)})
            return
        with conns_lock:
            conns[c] = s
        emit({"op": "opened", "c": c})
        threading.Thread(target=herdr_reader, args=(c, s), daemon=True).start()
    elif op == "line" and isinstance(c, int):
        with conns_lock:
            s = conns.get(c)
        if s is not None:
            try:
                s.sendall((str(msg.get("data", "")) + "\n").encode())
            except OSError:
                pass
    elif op == "close" and isinstance(c, int):
        with conns_lock:
            s = conns.pop(c, None)
        if s is not None:
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            s.close()


def main():
    os.makedirs(CACHE, exist_ok=True)
    lock = open(LOCK, "w")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        emit({"op": "log", "msg": "relay already running"})
        os._exit(3)
    # Listening before "hello": the host treats hello as ready to take hooks.
    threading.Thread(target=hook_listener, args=(bind_hook_socket(),), daemon=True).start()
    emit({"op": "hello", "v": 1})
    warned = False
    for raw in sys.stdin:
        if len(raw) > MAX_LINE:
            continue
        try:
            msg = json.loads(raw)
            if not isinstance(msg, dict):
                raise ValueError
        except ValueError:
            if not warned:
                emit({"op": "log", "msg": "ignored a non-JSON line from the host"})
                warned = True
            continue
        handle(msg)
    try:
        os.unlink(HOOK_SOCK)
    except OSError:
        pass
    os._exit(0)


main()
