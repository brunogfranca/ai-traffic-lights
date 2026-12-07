# Stop any running Claude Watcher and start a fresh one.
$tray = Join-Path $env:USERPROFILE '.vibesignal\claude-watcher.pyw'
$pyw = Join-Path $env:APPDATA 'uv\tools\vibesignal\Scripts\pythonw.exe'

Get-CimInstance Win32_Process -Filter "Name = 'pythonw.exe'" |
    Where-Object { $_.CommandLine -like '*claude-watcher.pyw*' } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

Start-Sleep -Milliseconds 500
Start-Process -FilePath $pyw -ArgumentList "`"$tray`"" -WorkingDirectory (Split-Path $tray)
Write-Host 'Claude Watcher restarted.'
