# Install vibesignal + Claude Watcher on Windows for a Luxafor Flag 2.
# Run from the repo root in Windows PowerShell:
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1
# Close the Luxafor app first: it holds the device and blocks vibesignal.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

# 1. uv (skip if present)
if (-not (Get-Command uv -ErrorAction SilentlyContinue)) {
    Write-Host 'Installing uv...'
    Invoke-RestMethod https://astral.sh/uv/install.ps1 | Invoke-Expression
    $env:Path = "$env:USERPROFILE\.local\bin;$env:Path"
}

# 2. vibesignal, pinned to 3.13 (hidapi has no wheel for newer Pythons yet)
uv tool install --python 3.13 vibesignal
$toolDir = Join-Path $env:APPDATA 'uv\tools\vibesignal'
$py = Join-Path $toolDir 'Scripts\python.exe'
$pyw = Join-Path $toolDir 'Scripts\pythonw.exe'

# 3. tray dependencies into the same environment
uv pip install --python $py pystray pillow

# 4. local patches (Windows 11 report-id byte, custom colours)
& $py (Join-Path $repo 'scripts\apply_patches.py')

# 5. tray app
$dest = Join-Path $env:USERPROFILE '.vibesignal'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item (Join-Path $repo 'tray\claude-watcher.pyw') $dest -Force
$tray = Join-Path $dest 'claude-watcher.pyw'

# 6. start at login
$startup = [Environment]::GetFolderPath('Startup')
$shell = New-Object -ComObject WScript.Shell
$lnk = $shell.CreateShortcut((Join-Path $startup 'Claude Watcher.lnk'))
$lnk.TargetPath = $pyw
$lnk.Arguments = "`"$tray`""
$lnk.WorkingDirectory = $dest
$lnk.Save()

# 7. (re)start it now
& (Join-Path $PSScriptRoot 'restart-tray.ps1')

Write-Host ''
Write-Host 'Done. Next:'
Write-Host '  Windows Claude Code hooks:  vibesignal install-hooks   (then see README for idle_prompt)'
Write-Host '  WSL Claude Code hooks:      python3 scripts/merge_wsl_hooks.py   (from WSL)'
