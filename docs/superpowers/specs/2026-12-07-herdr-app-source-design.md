# Design addendum: Herdr app source

Status: approved by owner · 2026-12-07 · extends `2026-12-06-cross-platform-app-design.md` §5.1–5.2

## Why

The owner's real setup is the **Herdr desktop app**, not the `herdr` CLI workspace. The app runs on **herdr-core**, a background service with a public (preview) API, and it already knows Claude Code's status: Claude reports itself with the OSC 7501 escape sequence, so no hooks or configuration are needed. The Windows and macOS apps each run their own core, which **aggregates the other machines** the user added (on the owner's PC: `wsl-ubuntu` and `macbook`). One connection can therefore show every machine on one light.

## What was verified (owner's machines, read-only, 7 Dec 2026)

- API: JSON-RPC 2.0, one message per line, `rpc.discover` returns OpenRPC 1.3.2. "Protocol generation 1", versions 0.1.21 (WSL) and 0.1.23 (Windows, Mac). Methods include `server.status`, `terminal.list`, `terminal.get`, `events.subscribe`, `machine.list`.
- Sockets:
  - Linux/WSL: `/run/user/<uid>/herdr-core/default.sock`, also exported to terminals as `HC_TERMINAL_SOCKET`.
  - macOS: `~/.local/state/herdr-core/default/default.sock`.
  - Windows: named pipe `\\.\pipe\herdr-core-<username>-default.sock`.
  - `HC_SOCKET` overrides the path (herdr-core docs).
- `terminal.list` (and the `events.subscribe` snapshot: `{"result":{"channel","seq","terminals":[...]}}`): each terminal has `address` (`t5`; `machine/t5` when listed by an aggregating core), `title` (the Claude session name, e.g. "Claude Light Project"), `cwd`, `state` (`live`/`finished`), `foreground.name` (`claude`), and `status: {"app":"claude-code","state":"working|blocked|done|idle|error","msg"?,"kind"?}`.
- Terminals export `HC_TERMINAL_ID` (= the local `address`, e.g. `t5`) and `HC_TERMINAL_SOCKET`.
- `server.status` → `{"core":{"id","name"}}`. On the Windows core, `machine.list` lists each added machine with `id` = that machine's core id (WSL core id `cc94398719f0…` = Windows-listed machine `wsl-ubuntu`). That is how a hook from WSL (`HC_TERMINAL_ID=t5`) maps to `wsl-ubuntu/t5`.

## Decisions

- **New source "Herdr app"**, a workspace manager like the Herdr CLI. The core generalises its Herdr-specific messages to **workspace managers** (`Herdr`, `HerdrApp`); the ownership rule stays the same: a hook event is dropped if **any** enabled workspace manager confirms it tracks that terminal with an agent.
- **Connection:** one `events.subscribe` connection to the **local** core (named pipe on Windows, Unix socket on macOS/Linux). The local core aggregates other machines, so no relay is needed for the Herdr app on Windows. Reconnects resync quietly; `WorkspaceDisconnected` only if reconnecting fails (as with the CLI).
- **Setting (owner decision):** Settings → Sources → Herdr app → "Show Herdr sessions from: **All my Herdr machines** (default) / **This computer only**", with the note "Works only for sessions running in the Herdr app. Sessions on other machines that aren't in the Herdr app aren't included." Sessions on this computer are always included, whether reported through Herdr or through hooks. "This computer" means the local core's own terminals plus, on Windows, machines whose core id belongs to one of this PC's WSL distros.
- **Hook matching:** hook lines gain `hc_terminal` (from `HC_TERMINAL_ID`). The app knows which core a hook came from: the local core for native hooks, or the WSL distro's core for relay hooks (the relay asks its core `server.status` once). It qualifies the id as `tN` for the local core or `<machine name>/tN` for another core.
- **Which terminals are sessions:** terminals with a `status.app` (Claude Code or any other agent reporting OSC 7501). Mapping: working → Working; blocked → Blocked ("Needs you"); done and error → Done; idle, clear or no status → no session (ends it); `state: finished` → ends it.
- **Row names:** the terminal `title`, else the last folder of `cwd`, else the address. Remote machines get a prefix: "macbook · ajenda-mobile-app-test".
- **Herdr CLI inside a Herdr app terminal:** the hook carries both `HERDR_PANE_ID` and `HC_TERMINAL_ID`; whichever enabled manager tracks it owns it.
- **Seen in Herdr counts as dismissed (owner decision, 7 Dec 2026):** a `done` terminal whose `herdr.seen` label has reached its `turn` count has no session (the Herdr app keeps `done` indefinitely; on the owner's machines 13 of 15 finished terminals were already seen). An unseen finish stays green until it is looked at in Herdr or dismissed here.
- **Dismissals stick for workspace managers:** "Dismiss all" keeps dismissed done rows from Herdr/Herdr app as hidden and acknowledged, so a resync or reconnect repeating `done` doesn't bring them back or blink; they return when the session's status changes.
- **Out of scope here:** showing "why blocked" (`status.kind`: permission/question/auth) in the popover (Plan 4); per-machine filters beyond the two options.

## Risks

- The API is a preview (protocol generation 1, 0.x). It is stated to "only grow"; a break needs a new generation. Check the generation in `hello`/`rpc.discover` and show "Herdr app version not supported" instead of misbehaving.
- No authentication on the socket: we only read (`server.status`, `machine.list`, `events.subscribe`) and never call commands that run or change anything.
- Event notification shapes beyond the snapshot are captured during Plan 3b, Task 1, before coding against them.
