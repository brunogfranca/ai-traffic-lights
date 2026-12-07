# "Signal" look for the setup wizard and Settings: design

Status: approved by the owner on 2026-12-07 ("go with B translucent", then "write the design doc and implement it").
Mockups: https://claude.ai/artifact/Uov2iSLQiPqMA8h1ugqkjz (page "B translucent · all screens").

## Why

The owner found the Plan 4b wizard and Settings "too simple" and wants the app to feel modern. They looked at three
directions (A Glass, B Signal, C Tactile), then see-through versions of A and B, and picked **B translucent**: dark,
smoky glass, with the light itself as the hero of each screen.

## Goals

- The wizard and the Settings window look like the mockups on the "B translucent · all screens" page.
- See-through where the OS supports it: Liquid Glass on macOS 26+, vibrancy on older macOS, Mica on Windows 11,
  solid dark on Windows 10.
- Content stays readable over any wallpaper: content panels are ~85% solid; only the frame shows through.
- The Light pane shows each status's blink pattern as a small wave, and a preview of what the light shows now.

## Non-goals

- No new settings and no behaviour change. Same fields, same save-on-change, same hooks logic.
- The popover is not restyled in this change.
- No light theme. The Signal look is dark in both OS modes, like Raycast. (If wrong: a light variant is a CSS-only follow-up.)

## Anti-goals

- Text that's hard to read over a bright wallpaper (the owner's feedback on the first translucent B).
- Fonts or images fetched from the network: everything ships in the app.

## Approaches considered

1. **A · Glass** (OS-settings look, light): safest, least distinctive.
2. **B · Signal** (dark, light as hero): chosen, in its translucent version.
3. **C · Tactile** (bright, chunky): friendliest, least "tool-like".

## What gets built

**Windows (Tauri):** the settings and wizard windows become transparent, with a forced dark theme and the OS
material applied as for the popover (shared `apply_material`). On macOS the title bar is an overlay
(`titleBarStyle: Overlay`, hidden title) so the glass runs edge to edge; the page leaves room for the window buttons.
Windows keeps its native (dark, Mica) title bar.

**Shared look (`signal.css`):** page tint `rgba(12,13,18,.64)` over the material (solid `#0c0d10` on Windows 10);
panels `rgba(18,20,27,.84)`, 1 px `rgba(255,255,255,.10)` border, bright top edge; text `#e9edf2`, secondary
`#b9c0ca`; status colours red `#ff453a`, green `#30d158`, amber `#ffb340`; headings in Space Grotesk (bundled, OFL),
body in the system font (Segoe UI Variable / SF Pro). Toggles are switches (`role="switch"`), primary buttons are
light pills, others are ghost pills.

**Settings:** tabs across the top (General / Sources / Light), then:
- General: an app card (icon, name, version, Check for updates disabled); "Behaviour" card (Clicking the icon,
  Start at login) and "Updates" card (Install updates automatically, Release notes disabled). Disabled items say
  "Applies once installed".
- Sources: "Herdr" card (Herdr app, Show Herdr sessions from, Herdr CLI); "Claude Code hooks" card (each location
  with a coloured status dot and its Install / Remove / Repair button); a "WSL distros to watch" strip, one switch per
  distro.
- Light: a hero card with a preview of the light (colour of what it shows now: red / green / amber / grey), name,
  connection line and "Play test sequence"; Max and Dimmed brightness sliders beside it; then one card per status
  (Needs you, Done, Working) with its blink wave and a 2×2 choice of Blink, then dim / Blink, then off / Dim / Off.
  Without a light: the preview is grey, the controls are disabled and the card says how to connect one.

**Wizard:** a thin progress bar, a heading in Space Grotesk, content on panels, and a footer with Back (ghost),
"i / n" and Next / Finish (light pill). A soft glow behind each step in its colour (welcome red, WSL and Light amber,
Pin blue, Done green). New pieces from the mockups: switches instead of checkboxes, a Copy button beside the WSL fix
command, a "Luxafor Flag connected" line on the Light step.

## Left to the builder

Exact spacing, how the wave is drawn (SVG polyline from a pure function), and how the preview gets the current
state (read-only, from the popover's last view).
