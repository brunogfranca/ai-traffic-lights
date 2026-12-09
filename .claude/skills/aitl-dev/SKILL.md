---
name: aitl-dev
description: How to work on the Tally Light app, formerly AI Traffic Lights (Tauri 2 + Rust tray app with Luxafor light support) in this repo, from idea to published release. Use this whenever you add a feature, fix a bug, restyle a screen (popover, Settings, setup wizard), touch hooks/Herdr/WSL sources, change how windows look on Windows or macOS, investigate a failing CI run, build or test the app on Windows with WSL or on a Mac, take UI screenshots, or cut, tag, write notes for or publish a release, even if the request doesn't name the skill.
---

# Working on Tally Light

This app ships to real people and auto-updates their installed copies, and its owner reviews hands-on on Windows (with WSL) and a Mac. Most time lost on this project went into the environment, platform quirks and "flaky" tests that were real bugs. This skill is the short path through those.

First read `docs/ARCHITECTURE.md`: the layout, the data flow, and the rules the code keeps along with the tests that pin them. Then use the references below as the task needs them.

| You're about to… | Read |
|---|---|
| build, run or test anything (Windows + WSL, or Mac) | `references/environment.md` |
| change how something looks, or add a screen | `references/design.md` |
| look at a red CI run or a flaky test | `references/ci-and-debugging.md` |
| cut a release or publish one | `references/releasing.md` |

## How a change goes

1. **Understand, then propose.** Read the relevant code and the specs or plans in `docs/superpowers/` before suggesting anything. For anything visual, show options on the design canvas first and let the owner pick (`references/design.md`). Don't write UI code before a direction is chosen.
2. **Branch.** Work on a branch in a worktree under the Windows drive (see `references/environment.md` for why), never directly on `main`.
3. **Test first.** Write the failing test and watch it fail for the right reason, then implement:
   - **Rust:** `cargo test`. The app crate's tests run on Windows.
   - **Pages:** `node app/ui/*.test.mjs` for the pure render functions.
   - **Glue and platform code:** keep it thin and put decisions in small pure functions that can be tested, as `material::choose`, `updates::after_check` and `hooks::needs_attention` do.
4. **Look at it.** For any UI change, render it with `scripts/shoot-ui.py` and read the screenshots before calling it done. This caught real bugs that tests didn't: a race between steps, a missing dropdown arrow, cut-off content.
5. **Prove it on every OS.** Run clippy and tests locally on Windows, then push the branch. CI runs Linux, Windows and macOS. That's the only macOS compile you get without the owner's Mac, and it has caught real macOS-only errors.
6. **Get a fresh review.** For anything non-trivial, have an independent reviewer subagent read the diff, then fix what's real. Review findings so far have included genuine cross-platform bugs.
7. **Ask, then ship.** Ask before merging to `main`, tagging or publishing. Releasing is in `references/releasing.md`.

## Things that have bitten before

- **Pages can't run outside Tauri on their own.** They read `window.__TAURI__`. `scripts/shoot-ui.py` stands in for it with sample data.
- **The installed app blocks a dev build.** It holds the single-instance lock, so a dev build just opens its popover and exits. Quit the installed app first, or test through a release.
- **Windows glass:**
  - Mica only tints with the wallpaper, so it looks solid.
  - Acrylic (build ≥ 22523) shows windows behind, blurred.
  - Frameless windows need DWM rounded corners on Windows 11, or the glass shows square edges.
- **macOS:**
  - The popover is a non-activating NSPanel. Don't rely on page focus events there; push data from Rust instead.
  - Window work must run on the main thread (`run_on_main_thread`).
  - Clicking a running app sends `RunEvent::Reopen`, not a second launch.
- **Never poll and redraw a page on a timer.** Replacing the DOM between mousedown and mouseup eats the click, and it drops focus and tooltips. Redraw on change only.
- **Focus rings:** WebView2 and WebKit ring the first button when a window opens. The pages show rings only after Tab (`data-kbd`).
- **A "flaky" test is a bug until shown otherwise.** Three here were races, one of them in the app itself. See `references/ci-and-debugging.md`.

## Working with the owner

- Talk in plain language: what changed, what they'll see, what to check. They know Python, not Rust.
- They usually ask for "native" execution: you implement every task yourself, then one independent reviewer checks the whole branch.
- Plans, specs and progress ledgers live in `docs/superpowers/` (plans, specs) and `.superpowers/sdd/<plan>/progress.md` (git-ignored). Record every deviation from a plan as a "Ruling:" line in the ledger, with what it costs if wrong.
- Before merging, list the decisions you made on their behalf and the findings you deferred.
- Release notes are short and user-facing: what's new in their terms, then install steps for each OS. Copy the style of the latest release.
