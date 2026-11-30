; Leantune NSIS installer hooks (bundle.windows.nsis.installerHooks).
;
; Uninstall: offer to undo every change Leantune made (from its backups),
; then always remove the "Leantune" Start with Windows task so nothing points
; at the removed exe. Silent uninstalls (/S) keep the current settings.
; Backups stay in %ProgramData%\Leantune, so a later reinstall can still undo.

!macro NSIS_HOOK_PREUNINSTALL
  MessageBox MB_YESNO|MB_ICONQUESTION "Undo every change Leantune made to Windows before uninstalling?$\r$\n$\r$\nYes puts back the original values from Leantune's backups.$\r$\nNo keeps your current settings." /SD IDNO IDNO leantune_skip_undo
    DetailPrint "Undoing Leantune's changes..."
    nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --undo-all'
    Pop $0
  leantune_skip_undo:
  nsExec::ExecToLog '"$SYSDIR\schtasks.exe" /Delete /TN Leantune /F'
  Pop $0
!macroend
