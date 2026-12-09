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
- **Tray icon:** the i, drawn in Rust (`tray_art.rs`) with the "medium" glow (the owner's pick for the tray; the "strong" glow is for the pages). Off is the plain i; on macOS it's a template image so the system colours it. Lit icons are colour images, so their stem is chosen to match the bar: macOS reads the status item's `effectiveAppearance` (on macOS 26 the menu bar follows the wallpaper, not only dark mode); Windows reads `SystemUsesLightTheme`. macOS draws the 18 pt design inside the 22 pt menu-bar box (44 px at 2x); Windows uses 32 px. The tray frames the i tightly (it fills ~90% of the height) with a shorter glow than the pages, so it reads at 16 px.
- **Known gap:** the stem colour is picked when the state changes. If the bar switches light/dark while an icon is lit, the stem stays as it was until the next change.
- **Full rename, no migration.** The product name sets the Windows install folder, the uninstall entry, the start-at-login entry and the macOS bundle name. The owner chose not to migrate old installs: uninstall "AI Traffic Lights" first, then install "Tally Light". An auto-update from an old version would leave two copies on Windows. The identifier (`io.github.brunogfranca.aitl`), the binary (`aitl`), the hook marker (`--aitl-v1`) and the repo name stay, so settings carry over.
