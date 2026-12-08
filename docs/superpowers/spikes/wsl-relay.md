# Spike: WSL relay, Herdr subscription and hook latency (Plan 1, Task 4)

Setup: Windows host (`spikes/wsl-relay`, Rust) runs `wsl.exe -d Ubuntu -e python3 -u -c "import base64;exec(base64.b64decode('<relay.py>'))"`. The script travels base64 on the command line (no quoting problems, ~6 KB), which keeps the relay's stdin free for commands. The relay listens on `~/.cache/aitl-spike/hook.sock`; the hook (`hook.sh`, python3 with `nc -U` fallback) sends one JSON line per call.

## Latency and reliability (Windows 11 + WSL2 Ubuntu, 6 Dec 2026)

Cross-clock "send→arrive" numbers are **not usable**: WSL's and Windows' clocks differed by tens of ms and drifted during a run (−75 → −11 ms). Measured instead as a **round trip on one clock**: hook stamps (WSL) → relay → Windows host → `ack` back over the relay's stdin → relay stamps (WSL).

| Case | Result |
|---|---|
| Hook process wall time (spawn → exit) | **~17 ms** (5 sequential runs timed with `date +%s%N` around the call in the session shell; not saved to a log) |
| Single hook round trip | **12.7–14.0 ms** |
| Burst of 50 parallel hooks | all 50 delivered; RTT p50 **29 ms**, p95 **42.5 ms**, max 47 ms; burst wall 88 ms |
| Real Claude Code run (`claude -p … --settings <test file>`, haiku) | UserPromptSubmit, PreToolUse, PostToolUse, Stop all arrived with `session_id`; RTT 12–14 ms each |
| Loss | **None** across 160+ hooks. (An apparent loss was my log pipeline: `tr` buffered output until 4 KB.) |
| `wsl.exe` stdout pipe | 5 000 lines, none lost |

One-way delivery is ≤ the RTT (legs may be asymmetric): far under the 100 ms target, and nowhere near Claude's 10 s hook timeout.

## Running-distro detection

`wsl.exe -l --running --quiet` prints UTF-16LE by default. With **`WSL_UTF8=1`** set in the child's environment (from the Windows side), it prints plain UTF-8, one distro per line (`Ubuntu`, `docker-desktop`). Poll this (e.g. every 30 s) to attach the relay only to running distros.

**Not tested: WSL stopped / `wsl --shutdown`.** Running it would have killed the Claude session doing the spike, which lives in WSL. **Unverified** (commonly documented, not observed here): `wsl.exe -d <distro> -e …` boots a stopped distro. The same likely applies to opening `\\wsl$\<distro>` paths. That is why the design forbids starting the relay until the poll shows the distro running. Still to observe: what the host sees when a distro shuts down mid-connection (expect relay stdout EOF → supervisor backoff). Test this from a Windows terminal, not from inside WSL.

## Herdr API (from `herdr api schema --json`, protocol 22)

- Requests are newline-delimited JSON over the Unix socket: `{"id": "<string>", "method": "<name>", "params": {...}}`. Socket: `$HERDR_SOCKET_PATH`, default `~/.config/herdr/herdr.sock` (present only while the Herdr server runs).
- Snapshot: `agent.list` (`EmptyParams`). Each agent has `pane_id`, `agent`, `agent_status` (`idle|working|blocked|done|unknown`), `name`, `cwd`, `agent_session`, among others.
- Events: `events.subscribe` with `{"subscriptions": [...]}`; envelope `{"event": <kind>, "data": {...}}`.
  - **`pane.agent_status_changed` requires a `pane_id`**: there is no global status stream. Subscribe to `pane.created`, `pane.closed` and `pane.agent_detected` globally (no pane id needed), and add a per-pane status subscription for every agent pane (from `agent.list` and from `pane.agent_detected`).

## Herdr live test (owner-run, 6 Dec 2026)

Claude in a Herdr pane (`w5:p1`); relay started after the pane existed. `agent.list` snapshot included the pane, `agent_status`, `workspace_id`, `tab_id` and `agent_session.value` = **Claude's own session id** (`source: "herdr:claude"`). Two `events.subscribe` calls (global + per pane) each answered `{"result":{"type":"subscription_started"}}`, then streamed events:

`{"event":"pane.agent_status_changed","data":{"agent":"claude","agent_status":"working","pane_id":"w5:p1","workspace_id":"w5"}}`

| Owner action | Herdr events |
|---|---|
| Prompt, watched it finish | working → idle |
| Permission prompt, waited, answered, finished (watching) | working → **blocked** → working → idle |
| Prompt, then **alt-tabbed to another window** (terminal lost focus; no Herdr pane switch) until it finished | working → **done** (and stays `done` after focusing back; `agent.list` shows `done`, `focused: true`, `completion_seq` 13) |

**Herdr semantics:** `done` means "finished while unseen"; finishing while you watch goes straight to `idle`. The terminal window losing focus counts as unseen (the owner alt-tabbed away; Herdr evidently uses terminal focus reporting). Switching to another pane *inside* Herdr (window still focused) also yields `done`: verified afterwards via `agent.list` (status `done`, `completion_seq` 13 → 17, `focused: false`; relay was not running for this one). That matches the core (Done = green; Idle ends the session). Consequence, for Plan 3 to note: in Herdr mode a session you watched finish doesn't blink green, while a plain hook-driven Claude session always does.

Not tested: a pane created after the relay started (needs the `pane.agent_detected` → add a per-pane subscription path); hook lines carrying `HERDR_PANE_ID` from inside a pane (the pane's Claude used the owner's real settings, not the spike hook; Herdr's own installed hook relies on the same variables, so they are *very likely* present, but **unverified**: no spike hook ever ran inside a Herdr pane).
