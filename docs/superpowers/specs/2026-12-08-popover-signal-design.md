# Popover in the "Signal" look (v0.1.1): short design

Approved by the owner on 2026-12-08 ("go with A"), from the options on the canvas
https://claude.ai/artifact/Uov2iSLQiPqMA8h1ugqkjz (page "Popover options", A · Signal list, Windows and macOS).

- **What:** the popover gets the dark translucent look of Settings and the wizard: glowing orb + headline
  (Space Grotesk), sessions in one panel (dot, name, status · time; seen-and-waiting dimmed), footer with
  Dismiss all, a light indicator and a Settings (gear) button. Same content and actions as before.
- **Always dark** (my call, matching Settings and the wizard): dark Mica on Windows 11, Liquid Glass with a
  dark appearance on macOS 26, solid on Windows 10.
- **Light indicator:** green "Luxafor" when connected, grey "No light" when not, amber "Luxafor" (with the
  warning as a tooltip) when the Luxafor app also controls the light.
- **Bug fixed:** the indicator showed "off" forever: the popover only learned the light's status from the
  engine's views, which are sent when sessions change (the first one before the light connects). The
  popover now asks for the live status each time it opens and every 2 s while open.
- **Release:** ships as v0.1.1, which also tests in-app updates from v0.1.0.
