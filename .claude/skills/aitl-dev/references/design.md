# Design and screenshots

## Contents
- How visual work goes
- The Signal look
- The logo
- Platform materials
- Screenshot checks

## How visual work goes

The owner picks the look from options; don't guess it.

1. **Draw options first.** Use a Design canvas artifact. The project's canvas is https://claude.ai/artifact/Uov2iSLQiPqMA8h1ugqkjz, with pages "Directions", "B translucent · all screens" and "Popover options". Add a new page there for new work instead of starting a new canvas, so everything stays comparable.
2. **Make each option comparable.**
   - Show it on the real window size, over a colourful "desktop" backdrop so translucency reads.
   - Show it in the states that matter: busy and quiet, connected and not.
   - Keep the app's real wording and data shape.
3. **Use stickies** for a one-line pitch and the trade-off of each option.
4. **Iterate on the owner's remarks** ("less transparent where the content is", "show the Mac version too", "unlit lamps keep their colour"), then implement the chosen one.
5. **Write a short design note** in `docs/superpowers/specs/` with the date, what was chosen and the calls you made.

## The Signal look

The chosen direction for all windows: dark, smoky glass, with the status light as the hero.

- **Tokens:**
  - Body tint: `rgba(12,13,18,.64)` (`.38` on Windows 11, solid `#0c0d10` on Windows 10).
  - Panels: `rgba(18,20,27,.84)` with a 1 px `rgba(255,255,255,.10)` border and a bright inset top edge.
  - Text `#e9edf2`, secondary text `#b9c0ca`.
  - Status colours: red `#ff453a`, green `#30d158`, amber `#ffb340`, grey `#6b7280`.
- **Type:** headings in Space Grotesk (bundled in `app/ui/fonts/`, OFL; never fetched from the network); body in the system font.
- **Files:** `app/ui/signal.css` (Settings and wizard) and `app/ui/popover.css` (popover). Keep the two consistent.
- **Content stays readable** over a bright wallpaper because panels are about 85% solid; only the frame shows through. The owner asked for that.
- **Light glow:** paint it on the whole window (for example `.pop:has(.hero.red)`), not inside one section, or it stops in a visible line.
- **Focus rings** only after Tab: `[data-kbd] :focus-visible`, with the page setting `data-kbd` on Tab and clearing it on pointer down and on window blur.

## The logo

The mark is a lowercase "i" whose dot is the status lamp. The website (https://tallylight.dev, repo `brunogfranca/tally-light`) uses the same mark; its design canvas is https://claude.ai/artifact/NSJB7VRqR2idgQUHyowh3Q, page "A · On Air" (`Main.dc.html`). Change the mark in both places, or not at all.

| Where | Glow | Code |
|---|---|---|
| Popover, wizard, Settings | strong (lamp glows and tints the top of the stem) | `app/ui/logo.js`, `logo(colour, extraClass)` |
| Website header, hero, wordmark | strong | the site's `app/components/marks.tsx` |
| Tray and menu bar | medium (`HALO_CENTRE` 0.6, `HALO_HALF` 0.21, `HALO_R` 14) | `app/src-tauri/src/tray_art.rs`, `i_rgba(colour, ink, size, inset)` |

- **Off or grey:** the plain "i", no lamp glow. On macOS the off icon is a template image (`set_icon_templated`), so the menu bar tints it; lit icons are full colour.
- **Ink follows the menu bar, not the app theme:** on macOS read the status item button's `effectiveAppearance`; on Windows the `SystemUsesLightTheme` registry value. `Ink::White` on dark bars, `Ink::Black` on light ones.
- **Tray sizes:** 44 px with inset 2/22 on macOS (drawn at 22 pt), 32 px on Windows. The frame is tight (`FRAME` (1, 1, 62)) so the "i" fills the slot; the owner found it too small before.
- **App icons** are generated from `icons/source.png`. Regenerate them all from it; don't hand-edit one size.
- **Owner's calls:** strong glow on pages, medium in the tray, plain "i" when off, and the earlier "i" (not the later redraw) for the website. Don't revisit these without asking.

## Platform materials

`app/src-tauri/src/material.rs` chooses the material and `popover::os_style` tells pages which one (`data-os` = `mac`, `win`, `win10`).

| OS | Material | Note |
|---|---|---|
| macOS 26 | Liquid Glass | `set_theme(Dark)` for the dark look |
| older macOS | vibrancy (HudWindow when dark) | |
| Windows 11 build ≥ 22523 | Acrylic | see-through; drawn by DWM, smooth when dragged |
| Windows 11 21H2 | Mica | only tints with the wallpaper; looks nearly solid |
| Windows 10 | none | the page paints solid |

Frameless windows (the popover) need `material::round_corners` on Windows 11. macOS window work must happen on the main thread.

## Screenshot checks

`scripts/shoot-ui.py` renders a real page (`popover`, `settings` or `wizard`) in a headless Chromium browser with a stand-in for `window.__TAURI__` and sample data. Read the PNGs it writes.

```
python3 scripts/shoot-ui.py popover --state busy --os win
python3 scripts/shoot-ui.py popover --state quiet --light NotConnected --os mac
python3 scripts/shoot-ui.py settings --pane light --light NotConnected
python3 scripts/shoot-ui.py wizard --step 3
python3 scripts/shoot-ui.py --help
```

- **Browser:** on WSL it drives Windows Edge (with Segoe UI, close to what Windows users see). On a Mac or Linux it uses Chrome, Edge or Chromium if installed, or the path in `$SHOOT_BROWSER`.
- **What it can't show:** the real OS glass, the title bar, or the NSPanel. Translucency is approximated by a colourful backdrop behind the page.
- **Mac-only behaviour can't be reproduced:** focus behaviour, Liquid Glass. Say so, and have the owner check on the Mac.
- **Popovers are pinned to 320 px** by the script: headless Chromium has a minimum window width, so without the pin it would crop the right side.
- **Add a page or state** by extending the `STATES` sample data in the script, rather than writing a one-off harness.
