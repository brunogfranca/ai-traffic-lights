# Tally Light: new name and logo

Date: 2026-12-09 · Status: chosen by the owner (website design canvas: https://claude.ai/artifact/NSJB7VRqR2idgQUHyowh3Q)

## What was chosen

- **Name:** "Tally Light", after the red light on a studio camera that tells the presenter they're on. Replaces the placeholder "AI Traffic Lights".
- **Logo:** a lowercase i whose dot is the lamp. Lit, the lamp glows and tints the top of the stem ("strong" glow). Off, it's the plain i with no glow.

## Where it's used

| Place | What shows |
|---|---|
| Popover headline | The i in the headline colour (red, green, amber); the plain i for All quiet. Replaces the orb. |
| Wizard welcome / done | A large red i / green i. Replaces the three lamps and the green orb. |
| Settings › General | The red i in the app-icon tile, next to "Tally Light". |
| App icon (Dock, taskbar, installer) | The red glowing i on the dark rounded square (`icons/source.png`, drawn to the macOS 824/1024 grid). |

The markup comes from one place, `app/ui/logo.js`. Gradient ids are per colour, so two colours can share a page.

## Calls made

- **Orbs that stand for the Luxafor light stay orbs:** the Light pane in Settings and the wizard's Light step show the physical light, not the brand.
- **The tray icon is unchanged** (a coloured dot). The i in the tray needs a template image when off and colour images when lit, with the stem matched to the menu bar's real appearance on macOS. That's a separate change; the design for it is on the canvas ("The i in the macOS menu bar").
- **Full rename, no migration.** The product name sets the Windows install folder, the uninstall entry, the start-at-login entry and the macOS bundle name. The owner chose not to migrate old installs: uninstall "AI Traffic Lights" first, then install "Tally Light". An auto-update from an old version would leave two copies on Windows. The identifier (`io.github.brunogfranca.aitl`), the binary (`aitl`), the hook marker (`--aitl-v1`) and the repo name stay, so settings carry over.
