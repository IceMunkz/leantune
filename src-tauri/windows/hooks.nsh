; Leantune NSIS installer hooks (bundle.windows.nsis.installerHooks).
;
; Uninstall: offer to undo every change Leantune made (from its backups),
; then always remove the "Leantune" Start with Windows task so nothing points
; at the removed exe. Silent uninstalls (/S) keep the current settings.
; Backups stay in %ProgramData%\Leantune, so a later reinstall can still undo.
;
; Install / upgrade: stop any running Leantune first, wherever it was started
; from (a copy outside the install folder would otherwise keep running and
; hold the single-instance lock). Afterwards point Start with Windows at the
; installed exe, and on silent installs start it in the tray straight away
; (the installer is already elevated, so there's no second UAC prompt).

!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM ${MAINBINARYNAME}.exe'
  Pop $0
  Sleep 500
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Pointing Start with Windows at this copy..."
  nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --register-startup'
  Pop $0
  ${If} ${Silent}
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --background'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  MessageBox MB_YESNO|MB_ICONQUESTION "Undo every change Leantune made to Windows before uninstalling?$\r$\n$\r$\nYes puts back the original values from Leantune's backups.$\r$\nNo keeps your current settings." /SD IDNO IDNO leantune_skip_undo
    DetailPrint "Undoing Leantune's changes..."
    nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --undo-all'
    Pop $0
  leantune_skip_undo:
  nsExec::ExecToLog '"$SYSDIR\schtasks.exe" /Delete /TN Leantune /F'
  Pop $0
!macroend
