; AI Traffic Lights NSIS hooks (Tauri inserts these into its installer template).
; On uninstall, remove our Claude Code hooks (this computer and running WSL distros)
; and the start-at-login entry.
; Skipped when an update reinstalls over the old version ($UpdateMode), or every
; update would strip the hooks.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\aitl.exe" uninstall-hooks --aitl-v1'
    ; The start-at-login entry (tauri-plugin-autostart names it after the product).
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "AI Traffic Lights"
  ${EndIf}
!macroend
