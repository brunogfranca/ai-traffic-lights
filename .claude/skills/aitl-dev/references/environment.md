# Building and testing

## Contents
- Windows with WSL (the main setup)
- A Mac
- Running the app
- Commands at a glance

## Windows with WSL

Claude Code usually runs inside WSL (Linux), but the app is a Windows program. Two toolchains are in play:

- **Linux `cargo`** (inside WSL) builds and tests `aitl-core`, `aitl-sources` and `aitl-dev` (the workspace's default members).
- **Windows `cargo.exe`** builds, lints and tests the app crate (`aitl-app`, binary `aitl`). Call it from WSL by its Windows path. Find it with:
  ```
  CMD=/mnt/c/Windows/System32/cmd.exe   # full path: WSL may not put Windows folders on PATH
  WINHOME=$(wslpath "$(cd /mnt/c && $CMD /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')")
  W="$WINHOME/.cargo/bin/cargo.exe"
  ```

**Keep app worktrees on the Windows drive.** Put them under `$WINHOME/dev/…` (the `/mnt/c/…` path). `cargo.exe` building from a `\\wsl$` path is slow and breaks build scripts. Create one with `git worktree add -b <branch> "$WINHOME/dev/ai-traffic-lights-<name>" main`; the Windows cargo then sees a normal `C:\…` path.

**Share one build cache.** Don't copy `target/` between worktrees: it grows past 7 GB and the copy alone takes over ten minutes. Point the Windows builds at one cache folder:
```
export CARGO_TARGET_DIR='C:\Users\<you>\dev\aitl-target' WSLENV=CARGO_TARGET_DIR/w
"$W" clippy -q -p aitl-app --all-targets -- -D warnings
"$W" test -q -p aitl-app
```
`WSLENV=…/w` forwards the variable to Windows programs. For Linux runs from a `/mnt/c` worktree, use a separate Linux target dir (for example under `/tmp`), so the two toolchains don't fight over the same `target/`.

**Pipe Windows output through `tr -d '\r'`** before grepping it.

**File permissions:** the repo sets `core.fileMode=false`, because the Windows drive makes every file look executable to git and Windows worktrees used to commit that. When adding a real script on Linux, make it executable in git with `git update-index --chmod=+x <file>`.

**WSL safety:**
- Never run `wsl --shutdown` from inside WSL: it kills your own session.
- Never `wsl.exe -d <distro>` a distro that isn't in `wsl.exe -l --running`, because that boots it. App code follows the same rule; keep it that way.

**Shell gotchas (zsh):**
- `pkill -f <pattern>` can match your own command line and kill your shell; the output shows exit code 144. Kill by PID (`$!`) or use `pgrep -x`.
- `set -- $var` doesn't split words in zsh. Write each call out, or use arrays.

## A Mac

- Install Rust, Xcode Command Line Tools and Node.
- Everything builds natively: `cargo test --workspace`, `cargo clippy -p aitl-app --all-targets -- -D warnings`, `cargo test -p aitl-app`.
- Run the app with `cargo run -p aitl-app` (debug) or build an installer with `cd app && npm ci && npm run tauri build`.
- The CI macOS job runs the same clippy and tests, so a green CI is a good first check when you have no Mac.

## Running the app

- **Debug run:** `"$W" run -p aitl-app` (Windows) or `cargo run -p aitl-app` (Mac).
- **Single instance:** if the installed release is running, it holds the lock and the dev build just opens the existing popover and exits. Quit the installed app first, from the tray menu → Quit, or on Windows with:
  ```
  powershell.exe -NoProfile -Command 'Get-Process aitl | Stop-Process'
  ```
  The PowerShell path from WSL is `/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe`.
- **Start at login:** any build that runs re-registers itself for start at login when that setting is on. The installed app points the entry back at itself on its next start.
- **First run:** settings live in the app config dir (`%APPDATA%\io.github.brunogfranca.aitl` or `~/Library/Application Support/io.github.brunogfranca.aitl`). To see the wizard again, move `settings.json` aside.
- **Local installer (Windows):** `"$W" install tauri-cli --version "^2" --locked` once, then run `"$W" tauri build --bundles nsis` in `app/src-tauri`. The final "no private key" error only means the update package wasn't signed; the installer itself is built.

## Commands at a glance

```
# Linux (WSL or CI): core + sources + page tests + release-script tests
cargo test --workspace --exclude aitl-app
for t in app/ui/*.test.mjs; do node "$t"; done
python3 -m unittest scripts/test_release.py

# Windows app crate (from WSL)
"$W" clippy -q -p aitl-app --all-targets -- -D warnings
"$W" test -q -p aitl-app

# Screenshots of a page (see design.md)
python3 scripts/shoot-ui.py popover --state busy --os win
```
