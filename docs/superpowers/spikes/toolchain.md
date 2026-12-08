# Toolchain (Plan 1, Task 1)

| Where | Tool | Version |
|---|---|---|
| Windows 11 | rustc | rustc 1.100.1 (20ddd0171 2026-11-25) |
| Windows 11 | cargo | cargo 1.100.1 (3acc79c0c 2026-11-05) |
| Windows 11 | MSVC | VS 2022 Build Tools, VCTools workload (winget Microsoft.VisualStudio.2022.BuildTools) |
| Windows 11 | OS | Microsoft Windows NT 10.0.26300.0 |
| WSL Ubuntu | rustc | rustc 1.100.1 (20ddd0171 2026-11-25) |
| WSL Ubuntu | C toolchain | build-essential (gcc 13) |
| macOS 26 | rustc / Xcode CLT | installed by owner via rustup + xcode-select (exact versions not recorded); built luxafor and tray spikes |

Tauri crates resolved for the tray spike: tauri 2.13.0, tauri-plugin-positioner 2.4.0, window-vibrancy 0.7.1.

The Tauri CLI was not installed: the spikes build with plain `cargo build`. It is needed for bundling installers (Plan 5).

The spikes worktree lives on the Windows drive (`C:\Users\bgfra\dev\ai-traffic-lights-spikes`) so Windows cargo builds natively; git runs from WSL.
