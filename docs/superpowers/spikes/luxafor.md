# Spike: Luxafor over `hidapi` (Plan 1, Task 2)

Device: Luxafor Flag (`04D8:F372`), one HID interface: usage page `0xff00`, usage `0x1`, interface 0, product string `LUXAFOR FLAG`. Crate: `hidapi` 2.x.

## Windows 11 (owner-verified, 6 Dec 2026)

| Check | Result |
|---|---|
| 9-byte write with leading report-id `0x00` (`[0, 1, 0xFF, R, G, B, 0, 0, 0]`) | **Works.** Light changes. |
| 8-byte write without report-id | **Silently ignored.** `write` still returns `Ok(9)`; the light keeps its previous colour. |
| Luxafor desktop app running (`LuxaforApp` process) and showing green | **Not locked.** Our write still returned `Ok(9)` and the light changed. Last writer wins. |
| Unplug during a loop | `open` fails with `HidApiError "No HID devices with requested VID/PID found in the system."` (~1/s while unplugged). No write error was observed (the unplug fell between writes). |
| Replug | `refresh_devices()` + `open(VID, PID)` recovers with no restart. |

## macOS 26 (owner-verified, 6 Dec 2026)

| Check | Result |
|---|---|
| 9-byte write with leading report-id `0x00` | **Works** (magenta shown). |
| 8-byte write without report-id | **Also works** on macOS (blue replaced magenta), unlike Windows. |
| Unplug during a loop | The in-flight write failed: `HidApiError "Device is disconnected"`; then `open` failed with "No HID devices with requested VID/PID found" (~1/s). |
| Replug | `refresh_devices()` + `open(VID, PID)` recovered with no restart. |
| Luxafor app running | Not tested on macOS. |

## Consequences for Plan 4 (Luxafor indicator)

- Always send the 9-byte form with the leading `0x00`, on **both** OSes: it works on Windows and macOS, while the 8-byte form fails silently on Windows. One code path. A successful `write` proves nothing on Windows, so the layout must simply be right.
- **On Windows** there is no "device busy" error with the Luxafor app (macOS untested; the `hold` second-process case was not run). On Windows, replace the planned "in use" message with: if a `LuxaforApp` process is running, show "The Luxafor app is also controlling your light; close it so the colours don't fight."
- Hot-plug (observed: macOS reports `Device is disconnected` on the write in flight; Windows only showed `open` failures because the unplug fell between writes). With rare writes, a stale handle is only found on the next write, so reopen *and retry that write*. Then: on any `open`/`write` error, drop the handle and retry `refresh_devices()` + `open` about once a second. The light's absence is not an error state.
- The earlier belief that "the Luxafor app blocks vibesignal" most likely came from the report-id bug, not from locking (plausible, not tested directly).
