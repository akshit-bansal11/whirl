; Per user, no administrator rights. makensis /DVERSION=x /DSTAGE=dir /DOUTFILE=file whirl.nsi
; STAGE holds whirl.exe, whirl-convert.exe, LICENSE and THIRD-PARTY-NOTICES.txt, and
; whirl-media.exe once it is built.
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "LogicLib.nsh"
!include "MUI2.nsh"
!include "WinVer.nsh"

Name "Whirl"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Whirl"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Whirl"
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\whirl.exe"

!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Whirl"
VIAddVersionKey "FileDescription" "Whirl setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT licence"

; Asks a running Whirl to quit, as its menu does, and waits while it finishes up. A program that
; still holds the file (an older build has no such window) is left to the person.
!macro CloseWhirl un
Function ${un}CloseWhirl
  FindWindow $0 "WhirlShell"
  ${If} $0 <> 0
    SendMessage $0 0x0010 0 0 /TIMEOUT=2000
  ${EndIf}
  StrCpy $1 0
  retry:
    ${IfNot} ${FileExists} "$INSTDIR\whirl.exe"
      Return
    ${EndIf}
    ClearErrors
    FileOpen $2 "$INSTDIR\whirl.exe" a
    ${IfNot} ${Errors}
      FileClose $2
      Return
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 < 60
      Sleep 200
      Goto retry
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Whirl is still running. Quit it from its tray icon, then choose Retry." /SD IDCANCEL IDRETRY again
    SetErrorLevel 2
    Abort
  again:
    StrCpy $1 0
    Goto retry
FunctionEnd
!macroend
!insertmacro CloseWhirl ""
!insertmacro CloseWhirl "un."

; One place only: a /D= on the command line is ignored.
Function .onInit
  ; The programs import functions that came with version 1607 (build 14393) and would not start.
  ${IfNot} ${AtLeastBuild} 14393
    MessageBox MB_OK|MB_ICONSTOP "Whirl needs Windows 10 version 1607 or later, or Windows 11." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $INSTDIR "$LOCALAPPDATA\Whirl"
FunctionEnd

Section
  Call CloseWhirl
  SetOutPath "$INSTDIR"
  File "${STAGE}\whirl.exe"
  File "${STAGE}\whirl-convert.exe"
  !if /FileExists "${STAGE}\whirl-media.exe"
    File "${STAGE}\whirl-media.exe"
  !endif
  File "${STAGE}\LICENSE"
  File "${STAGE}\THIRD-PARTY-NOTICES.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Whirl.lnk" "$INSTDIR\whirl.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Whirl"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\whirl.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

; Only what the installer and the app's Start with Windows switch made. The config stays.
Section "Uninstall"
  Call un.CloseWhirl
  Delete "$INSTDIR\whirl.exe"
  Delete "$INSTDIR\whirl-convert.exe"
  Delete "$INSTDIR\whirl-media.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\uninstall.exe"
  ; The add-ons: each file Whirl downloads by its name (a test of the list checks this), its own
  ; records and half files. An upgrade leaves them all.
  ; Not through a junction or a link (FILE_ATTRIBUTE_REPARSE_POINT): files of the same names
  ; elsewhere could be anyone's. There are no folders in it.
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\addons") i .r0'
  IntOp $1 $0 & 0x400
  ${If} $0 == -1
  ${OrIf} $1 = 0
    Delete "$INSTDIR\addons\yt-dlp.exe"
    Delete "$INSTDIR\addons\qjs.exe"
    Delete "$INSTDIR\addons\realesrgan-ncnn-vulkan.exe"
    Delete "$INSTDIR\addons\vcomp140.dll"
    Delete "$INSTDIR\addons\realesrgan-x4plus.bin"
    Delete "$INSTDIR\addons\realesrgan-x4plus.param"
    Delete "$INSTDIR\addons\realesrgan-x4plus-anime.bin"
    Delete "$INSTDIR\addons\realesrgan-x4plus-anime.param"
    Delete "$INSTDIR\addons\RealESRGAN_General_x4_v3.bin"
    Delete "$INSTDIR\addons\RealESRGAN_General_x4_v3.param"
    Delete "$INSTDIR\addons\4xHFA2k.bin"
    Delete "$INSTDIR\addons\4xHFA2k.param"
    Delete "$INSTDIR\addons\*.addon.json"
    Delete "$INSTDIR\addons\*.whirl-part"
    Delete "$INSTDIR\addons\*.whirl-old"
    RMDir "$INSTDIR\addons"
  ${EndIf}
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Whirl.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Whirl"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Whirl"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
