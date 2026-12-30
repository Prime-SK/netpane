; Netpane NSIS installer hooks — automatically registers and starts NetpaneService
; when installing system-wide with Administrator privileges, and removes it on uninstall.

!macro NSIS_HOOK_POSTINSTALL
  IfFileExists "$INSTDIR\netpane-daemon.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\netpane-daemon.exe" --install-service'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  IfFileExists "$INSTDIR\netpane-daemon.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\netpane-daemon.exe" --uninstall-service'
!macroend
