; Netpane Pure-Rust Windows NSIS Installer
; Bundles `netpane.exe` (GPUI DirectX 11 UI) + `netpane-daemon.exe` (ETW + WFP Windows Service)
; with zero WebView2 or Node.js runtime dependencies.

!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif

Name "Netpane ${VERSION}"
OutFile "..\target\release\bundle\Netpane-${VERSION}-x64-setup.exe"
InstallDir "$PROGRAMFILES64\Netpane"
InstallDirRegKey HKLM "Software\Netpane" "InstallDir"
RequestExecutionLevel admin
Unicode True
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\icons\icon.ico"
!define MUI_UNICON "..\assets\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\netpane.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Netpane"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Netpane Core" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"

  ; Stop any running Netpane processes cleanly before overwriting binaries
  nsExec::ExecToLog 'taskkill /F /IM netpane.exe'
  IfFileExists "$INSTDIR\netpane-daemon.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\netpane-daemon.exe" --uninstall-service'

  File "..\target\release\netpane.exe"
  File "..\target\release\netpane-daemon.exe"
  File "..\LICENSE"
  File "..\THIRD_PARTY_NOTICES.md"

  ; Register and start the elevated background ETW + WFP Windows Service
  nsExec::ExecToLog '"$INSTDIR\netpane-daemon.exe" --install-service'

  ; Start Menu & Desktop shortcuts
  CreateDirectory "$SMPROGRAMS\Netpane"
  CreateShortcut "$SMPROGRAMS\Netpane\Netpane.lnk" "$INSTDIR\netpane.exe"
  CreateShortcut "$SMPROGRAMS\Netpane\Uninstall Netpane.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Netpane.lnk" "$INSTDIR\netpane.exe"

  ; Windows Add/Remove Programs registration
  WriteRegStr HKLM "Software\Netpane" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "DisplayName" "Netpane"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "Publisher" "Netpane Contributors"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "DisplayIcon" "$INSTDIR\netpane.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane" "NoRepair" 1

  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /F /IM netpane.exe'
  IfFileExists "$INSTDIR\netpane-daemon.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\netpane-daemon.exe" --uninstall-service'

  Delete "$DESKTOP\Netpane.lnk"
  RMDir /r "$SMPROGRAMS\Netpane"

  Delete "$INSTDIR\netpane.exe"
  Delete "$INSTDIR\netpane-daemon.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Netpane"
  DeleteRegKey HKLM "Software\Netpane"
SectionEnd
