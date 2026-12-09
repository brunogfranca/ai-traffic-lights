# AI Traffic Lights

Tray/menu-bar app (Tauri 2 + Rust) that shows whether AI coding agents need you, on screen and on a Luxafor light.

- Before building, fixing or releasing anything here, use the project skill `aitl-dev` (`.claude/skills/aitl-dev/`). How the code fits together: `docs/ARCHITECTURE.md`.
- Never run `wsl --shutdown` from inside WSL: it kills the session you're running in.
- Never start a stopped WSL distro: probe or change only distros that `wsl.exe -l --running` lists. The app and its tests follow the same rule.
- Ask the owner before merging, pushing to `main`, tagging or publishing a release. A tag builds signed installers, and a published release auto-updates everyone's installed app.
- Never commit keys, certificates or passwords: the repo is public. Release secrets live in GitHub Actions secrets and `~/.tauri/`.
- Tell the owner plainly what changed and what they should check. They review hands-on, on Windows (with WSL) and on a Mac.
