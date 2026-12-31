; FrameLens FPS installer (NSIS). Installs for the current Windows user only:
; no admin rights, nothing outside your own user folders, and nothing that
; touches games. The app itself stays read only; the installer writes only
; its own files, its shortcuts and Windows' "Installed apps" entry.
; FrameLens is 64-bit only, so the installer is too
Target amd64-unicode
!define APPNAME "FrameLens FPS"
!ifndef VERSION
  !define VERSION "1.0.5"
!endif
; the release folder to package: makensis -DSRC="path\to\FrameLens FPS" FrameLensFPS.nsi
!ifndef SRC
  !define SRC "FrameLens FPS"
!endif
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FrameLensFPS"

Name "${APPNAME} ${VERSION}"
OutFile "FrameLens FPS Setup ${VERSION}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "${UNKEY}" "InstallLocation"
SetCompressor /SOLID lzma
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "Nyeneime Ibokessien"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Nyeneime Ibokessien, MIT License"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!define MUI_ICON "app.ico"
!define MUI_UNICON "app.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "header.bmp"

!define MUI_WELCOMEPAGE_TEXT "This installs ${APPNAME} ${VERSION} for you on this PC.$\r$\n$\r$\nFrameLens only reads: it never opens, injects into or reads the memory of a game, and installs no drivers.$\r$\n$\r$\nNo admin rights are needed. Your settings, history and benchmarks are kept if FrameLens is already installed."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${SRC}\LICENSE.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APPNAME}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APPNAME} now"
!define MUI_FINISHPAGE_TEXT "${APPNAME} is installed. It runs from the tray icon by the clock.$\r$\n$\r$\nTo start it with Windows, tick Start with Windows in App settings, Overlay."
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; FrameLens must be closed so its files can be replaced
!macro WaitClosed UN
Function ${UN}WaitClosed
  again:
    FindWindow $0 "FrameLensFPSOverlay"
    StrCmp $0 0 done
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APPNAME} is running. Close it from its tray icon by the clock (right click, Quit), then click Retry." /SD IDCANCEL IDRETRY again
    Abort
  done:
FunctionEnd
!macroend
!insertmacro WaitClosed ""
!insertmacro WaitClosed "un."

Function .onInit
  Call WaitClosed
FunctionEnd

Section "${APPNAME} (required)" SecApp
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${SRC}\${APPNAME}.exe"
  File "${SRC}\PresentMon-2.6.1-x64.exe"
  File "${SRC}\README.txt"
  File "${SRC}\LICENSE.txt"
  File "${SRC}\PresentMon licence.txt"
  File "${SRC}\recipes.txt"
  SetOutPath "$INSTDIR\fonts licence"
  ; licences for fonts no longer shipped (1.0.5 removed their styles)
  Delete "$INSTDIR\fonts licence\Creepster licence.txt"
  Delete "$INSTDIR\fonts licence\Elite licence.txt"
  Delete "$INSTDIR\fonts licence\Bowlby licence.txt"
  Delete "$INSTDIR\fonts licence\PressStart licence.txt"
  File "${SRC}\fonts licence\*.txt"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall ${APPNAME}.exe"
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${APPNAME}.exe"
  ; Windows' Installed apps list (this user only)
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "Nyeneime Ibokessien"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${APPNAME}.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "URLInfoAbout" "https://github.com/nyessien/FrameLensFPS"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall ${APPNAME}.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall ${APPNAME}.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop shortcut" SecDesk
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${APPNAME}.exe"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "The app, PresentMon (for FPS and frame times) and their licences. Adds ${APPNAME} to the Start menu."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesk} "A shortcut on your desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function un.onInit
  Call un.WaitClosed
FunctionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APPNAME}.exe"
  Delete "$INSTDIR\PresentMon-2.6.1-x64.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\PresentMon licence.txt"
  Delete "$INSTDIR\recipes.txt"
  Delete "$INSTDIR\fonts licence\*.txt"
  RMDir "$INSTDIR\fonts licence"
  Delete "$INSTDIR\Uninstall ${APPNAME}.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; the Start with Windows shortcut the app makes, if it was on
  Delete "$SMSTARTUP\${APPNAME}.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  ; settings, history, benchmarks and profiles: kept unless you say otherwise
  IfFileExists "$APPDATA\${APPNAME}\*.*" 0 kept
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your FrameLens settings, game history, benchmarks and profiles?$\r$\n$\r$\nChoose No to keep them for a later install." /SD IDNO IDNO kept
    RMDir /r "$APPDATA\${APPNAME}"
  kept:
SectionEnd
