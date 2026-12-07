# herdr-core fixtures

Captured read-only from the owner's machines on 7 Dec 2026 (herdr-core 0.1.21 in WSL, 0.1.23 on Windows/Mac), then trimmed and anonymised (paths, titles, ids).

- `snapshot.json`, `event_status_working.json`, `heartbeat.json`: WSL core, `events.subscribe`.
- `snapshot_aggregated.json` and `event_*_remote.json`: the Windows core's stream (it aggregates `wsl-ubuntu` and `macbook`), during a prompt, finish and `/rename` in a Mac terminal.
- `server_status_*.json`, `machine_list.json`: shapes captured live; core ids replaced with fake but consistent ones (the WSL core id equals the `wsl-ubuntu` machine id).
