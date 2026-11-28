; Trove Desktop Windows NSIS Installer Script
; Builds a per-user Windows setup executable with Start Menu shortcut, Desktop shortcut,
; Add/Remove Programs registration, and a clean uninstaller.
;
; Usage (standalone):
;   makensis /DVERSION=0.2.0 /DSOURCE_DIR=..\..\target\release apps\desktop\windows\installer.nsi

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "0.2.0"
!endif

!ifndef SOURCE_DIR
  !define SOURCE_DIR "..\..\target\x86_64-pc-windows-msvc\release"
!endif

!define APP_NAME "Trove"
!define APP_PUBLISHER "Velofy / Anish"
!define APP_URL "https://trove.velofy.co"
!define APP_EXE "trove-desktop.exe"
!define CLI_EXE "trove.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\co.velofy.trove"

Name "${APP_NAME} ${VERSION}"
OutFile "Trove-${VERSION}-windows-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Trove"
InstallDirRegKey HKCU "Software\Velofy\Trove" "InstallDir"
RequestExecutionLevel user
Unicode true
SetCompressor /SOLID lzma

; Modern UI configuration
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Trove HQ Studio"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Trove Desktop & Local Engine (Required)" SecCore
  SectionIn RO

  SetOutPath "$INSTDIR"
  File "${SOURCE_DIR}\${APP_EXE}"
  File /nonfatal "${SOURCE_DIR}\${CLI_EXE}"

  ; Persist install directory
  WriteRegStr HKCU "Software\Velofy\Trove" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Velofy\Trove" "Version" "${VERSION}"

  ; Write uninstaller
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Register in Windows Add/Remove Programs (per-user)
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start Menu Shortcut" SecStartMenu
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

; Optional Tauri NSIS installer hook macros (invoked when included via tauri.conf.json)
!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$APPDATA\Trove"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'taskkill /F /IM trove-desktop.exe /T'
!macroend

Section "Uninstall"
  ; Stop running desktop instance cleanly if active
  nsExec::ExecToLog 'taskkill /F /IM ${APP_EXE} /T'

  ; Remove shortcuts
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Remove binaries & uninstaller (preserves user vault in %APPDATA%\Trove)
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${CLI_EXE}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  ; Clean registry keys
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\Velofy\Trove"
SectionEnd
