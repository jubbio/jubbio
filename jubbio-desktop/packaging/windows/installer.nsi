; Jubbio for Windows: installer and uninstaller (per user, no administrator rights).
;
; It is also the way people on the Electron app move to this client. The Electron app's updater (electron-updater)
; downloads this file from the update feed like it did its own installer and runs it as
;
;     Jubbio-Setup.exe --updated /S --force-run
;
; so this script reproduces what that installer set up, in the same places, and replaces the Electron files:
;
;   * install folder    HKCU\Software\<APP_GUID>\InstallLocation, else %LOCALAPPDATA%\Programs\Jubbio
;                       (the Electron installer used ...\Programs\jubbio-client; an existing folder is kept)
;   * uninstall entry   HKCU\...\Uninstall\<APP_GUID> (same key, so "Apps & features" shows one Jubbio)
;   * shortcuts         Start menu "Jubbio.lnk"; desktop "Jubbio.lnk" on a fresh install or when it already exists
;   * auto start        the HKCU Run value "Jubbio" is repointed (and gets --autostart) when it exists
;   * jubbio:// links   HKCU\Software\Classes\jubbio
;
; Nothing in the user's data is touched (%APPDATA%\Jubbio, %APPDATA%\jubbio-client, the credential manager): the app
; imports the Electron app's signed-in accounts itself on its first start (src/legacy_session.rs).
;
; The new files are written next to the old ones first (.stage) and only then replace them, so a failure while writing
; (a full disk, say) leaves the working Electron install alone.
;
; Build (NSIS 3, paths absolute):
;   makensis /DVERSION=4.0.0 /DAPP_EXE=C:\x\Jubbio.exe /DUPDATER_EXE=C:\x\Jubbio-Updater.exe /DICON=C:\x\jubbio.ico /DOUT_FILE=C:\x\Jubbio-Setup.exe installer.nsi
;
; Switches: /S silent, --updated (an update: no desktop shortcut is created), --force-run (start the app afterwards even
; when silent); /INSTDIR=<folder> and /NOSYSTEM (skip processes, shortcuts, registry and launching) exist for tests.
Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!ifndef VERSION
  !error "Pass /DVERSION=x.y.z"
!endif
!ifndef APP_EXE
  !error "Pass /DAPP_EXE=<path of Jubbio.exe>"
!endif
!ifndef UPDATER_EXE
  !error "Pass /DUPDATER_EXE=<path of Jubbio-Updater.exe>"
!endif
!ifndef ICON
  !error "Pass /DICON=<path of jubbio.ico>"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "Jubbio-Setup.exe"
!endif

; The names below can be overridden on the command line (/DAPP_GUID=..., /DSHORTCUT_NAME=..., /DPROTOCOL_KEY=...,
; /DRUN_VALUE=..., /DRUN_ALT_VALUE=..., /DNO_KILL) so that a test build touches none of the real install's registry entries, shortcuts
; or processes.
!define APP_NAME "Jubbio"
!ifndef APP_GUID
  !define APP_GUID "8f290ac9-707f-5674-95ec-6de5425ed020"
!endif
!ifndef SHORTCUT_NAME
  !define SHORTCUT_NAME "Jubbio"
!endif
!ifndef RUN_VALUE
  !define RUN_VALUE "Jubbio"
!endif
!ifndef RUN_ALT_VALUE
  !define RUN_ALT_VALUE "com.jubbio.desktop"
!endif
!define APP_KEY "Software\${APP_GUID}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_GUID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!ifndef PROTOCOL_KEY
  !define PROTOCOL_KEY "Software\Classes\jubbio"
!endif

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!insertmacro GetParameters
!insertmacro GetOptions
!insertmacro GetSize

Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Jubbio"
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true
BrandingText " "
ManifestDPIAware true

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "Jubbio"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "Jubbio Setup"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "CompanyName" "Jubbio"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "Jubbio"
VIAddVersionKey /LANG=${LANG_TURKISH} "LegalCopyright" "Jubbio"
VIAddVersionKey /LANG=${LANG_TURKISH} "ProductName" "Jubbio"
VIAddVersionKey /LANG=${LANG_TURKISH} "FileDescription" "Jubbio Kurulumu"
VIAddVersionKey /LANG=${LANG_TURKISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_TURKISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_TURKISH} "CompanyName" "Jubbio"

LangString CannotReplace ${LANG_ENGLISH} "Jubbio could not be updated because it is still running. Close Jubbio and run the setup again."
LangString CannotReplace ${LANG_TURKISH} "Jubbio hâlâ çalıştığı için güncellenemedi. Jubbio'yu kapatıp kurulumu yeniden çalıştırın."
LangString CannotWrite ${LANG_ENGLISH} "The files could not be written. Check the free disk space and run the setup again."
LangString CannotWrite ${LANG_TURKISH} "Dosyalar yazılamadı. Boş disk alanını kontrol edip kurulumu yeniden çalıştırın."

Var Updated
Var ForceRun
Var NoSystem

Function .onInit
  ${GetParameters} $0
  StrCpy $Updated 0
  StrCpy $ForceRun 0
  StrCpy $NoSystem 0
  ClearErrors
  ${GetOptions} $0 "--updated" $1
  ${IfNot} ${Errors}
    StrCpy $Updated 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "--force-run" $1
  ${IfNot} ${Errors}
    StrCpy $ForceRun 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/NOSYSTEM" $1
  ${IfNot} ${Errors}
    StrCpy $NoSystem 1
  ${EndIf}

  ; The folder: an explicit /INSTDIR=, else where the Electron (or a former) install is, else the default.
  ClearErrors
  ${GetOptions} $0 "/INSTDIR=" $1
  ${If} ${Errors}
  ${OrIf} $1 == ""
    ReadRegStr $1 HKCU "${APP_KEY}" "InstallLocation"
    ${If} $1 != ""
    ${AndIf} ${FileExists} "$1\*.*"
      StrCpy $INSTDIR $1
    ${EndIf}
  ${Else}
    StrCpy $INSTDIR $1
  ${EndIf}
  StrCpy $0 $INSTDIR "" -1
  ${If} $0 == "\"
    StrCpy $INSTDIR $INSTDIR -1
  ${EndIf}
FunctionEnd

Function StopApp
  !ifndef NO_KILL
    ; No /T: the installer is started by the Electron app's updater, so it is a child of the very process it kills
    ; (the app's helper processes carry the same image name and are killed by name anyway).
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM Jubbio.exe'
    Pop $0
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM Jubbio-Updater.exe'
    Pop $0
    Sleep 1200
  !endif
FunctionEnd

Function Fail
  Pop $0
  RMDir /r "$INSTDIR\.stage"
  IfSilent +2
  MessageBox MB_OK|MB_ICONSTOP "$0"
  SetErrorLevel 2
  Abort
FunctionEnd

; Empties the install folder of the former app (the Electron files, or an earlier version of this one), but only a
; folder that is called Jubbio or jubbio-client: a custom folder is never wiped.
Function RemoveFormerFiles
  StrCpy $0 $INSTDIR "" -7
  StrCpy $1 $INSTDIR "" -14
  ${If} $0 != "\Jubbio"
  ${AndIf} $1 != "\jubbio-client"
    Return
  ${EndIf}
  FindFirst $2 $3 "$INSTDIR\*.*"
  ${While} $3 != ""
    ${If} $3 != "."
    ${AndIf} $3 != ".."
    ${AndIf} $3 != ".stage"
      ${If} ${FileExists} "$INSTDIR\$3\*.*"
        RMDir /r "$INSTDIR\$3"
      ${Else}
        Delete "$INSTDIR\$3"
      ${EndIf}
    ${EndIf}
    FindNext $2 $3
  ${EndWhile}
  FindClose $2
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  ${If} $NoSystem == 0
    Call StopApp
  ${EndIf}

  ; 1. The new files, next to the old ones.
  RMDir /r "$INSTDIR\.stage"
  CreateDirectory "$INSTDIR\.stage"
  ${IfNot} ${FileExists} "$INSTDIR\.stage\*.*"
    Push "$(CannotWrite)"
    Call Fail
  ${EndIf}
  SetOutPath "$INSTDIR\.stage"
  ClearErrors
  File "/oname=Jubbio.exe" "${APP_EXE}"
  File "/oname=Jubbio-Updater.exe" "${UPDATER_EXE}"
  ${If} ${Errors}
    Push "$(CannotWrite)"
    Call Fail
  ${EndIf}
  SetOutPath "$INSTDIR"

  ; 2. Out with the former files; a program that still holds one gets killed and the delete retried.
  Call RemoveFormerFiles
  StrCpy $R9 0
  ${Do}
    Delete "$INSTDIR\Jubbio.exe"
    Delete "$INSTDIR\Jubbio-Updater.exe"
    ${IfNot} ${FileExists} "$INSTDIR\Jubbio.exe"
    ${AndIfNot} ${FileExists} "$INSTDIR\Jubbio-Updater.exe"
      ${ExitDo}
    ${EndIf}
    IntOp $R9 $R9 + 1
    ${If} $R9 >= 10
      Push "$(CannotReplace)"
      Call Fail
    ${EndIf}
    ${If} $NoSystem == 0
      Call StopApp
    ${EndIf}
    Sleep 500
  ${Loop}

  ; 3. In with the new ones.
  ClearErrors
  Rename "$INSTDIR\.stage\Jubbio.exe" "$INSTDIR\Jubbio.exe"
  Rename "$INSTDIR\.stage\Jubbio-Updater.exe" "$INSTDIR\Jubbio-Updater.exe"
  ${If} ${Errors}
    Push "$(CannotWrite)"
    Call Fail
  ${EndIf}
  RMDir "$INSTDIR\.stage"
  WriteUninstaller "$INSTDIR\Uninstall Jubbio.exe"

  ${If} $NoSystem == 0
    CreateShortCut "$SMPROGRAMS\${SHORTCUT_NAME}.lnk" "$INSTDIR\Jubbio.exe" "" "$INSTDIR\Jubbio.exe" 0
    ExecWait '"$INSTDIR\Jubbio.exe" --register-notification-shortcut "$SMPROGRAMS\${SHORTCUT_NAME}.lnk"' $0
    ${If} $0 != 0
      DetailPrint "Could not register Jubbio's Windows notification shortcut ($0)"
    ${EndIf}
    ${If} $Updated == 0
    ${OrIf} ${FileExists} "$DESKTOP\${SHORTCUT_NAME}.lnk"
      CreateShortCut "$DESKTOP\${SHORTCUT_NAME}.lnk" "$INSTDIR\Jubbio.exe" "" "$INSTDIR\Jubbio.exe" 0
    ${EndIf}

    WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${APP_KEY}" "ShortcutName" "${SHORTCUT_NAME}"
    WriteRegDWORD HKCU "${APP_KEY}" "KeepShortcuts" 1

    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Jubbio"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Jubbio"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Comments" "Jubbio Desktop App"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Jubbio.exe,0"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall Jubbio.exe" /currentuser'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall Jubbio.exe" /currentuser /S'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "HelpLink" "https://jubbio.com"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://jubbio.com"
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

    WriteRegStr HKCU "${PROTOCOL_KEY}" "" "URL:Jubbio Protocol"
    WriteRegStr HKCU "${PROTOCOL_KEY}" "URL Protocol" ""
    WriteRegStr HKCU "${PROTOCOL_KEY}\DefaultIcon" "" '"$INSTDIR\Jubbio.exe",0'
    WriteRegStr HKCU "${PROTOCOL_KEY}\shell\open\command" "" '"$INSTDIR\Jubbio.exe" "%1"'

    ; Auto start was on: keep it on, now for this client.
    ReadRegStr $0 HKCU "${RUN_KEY}" "${RUN_VALUE}"
    ${If} $0 != ""
      WriteRegStr HKCU "${RUN_KEY}" "${RUN_VALUE}" '"$INSTDIR\Jubbio.exe" --autostart'
    ${EndIf}
    ; Some Electron builds registered the auto start under the app id instead of the name.
    ReadRegStr $0 HKCU "${RUN_KEY}" "${RUN_ALT_VALUE}"
    StrLen $1 "$INSTDIR"
    IntOp $1 $1 + 1
    StrCpy $2 $0 $1 1
    ${If} $2 == "$INSTDIR\"
      WriteRegStr HKCU "${RUN_KEY}" "${RUN_VALUE}" '"$INSTDIR\Jubbio.exe" --autostart'
      DeleteRegValue HKCU "${RUN_KEY}" "${RUN_ALT_VALUE}"
    ${EndIf}
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${EndIf}

  ; Start the app after an update (--force-run) and after a normal install; a silent run without it stays quiet.
  ${If} $NoSystem == 0
    StrCpy $0 $ForceRun
    IfSilent +2
    StrCpy $0 1
    ${If} $0 == 1
      SetOutPath "$TEMP"
      Exec '"$INSTDIR\Jubbio.exe"'
    ${EndIf}
  ${EndIf}
SectionEnd

Function .onInstFailed
  RMDir /r "$INSTDIR\.stage"
FunctionEnd

Section "Uninstall"
  ; Processes, shortcuts and registry entries belong to the registered install: an uninstaller run from another folder
  ; (a copy, a test) only removes its own files.
  StrCpy $9 0
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    StrCpy $9 1
  ${EndIf}
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    StrCpy $9 1
  ${EndIf}

  ${If} $9 == 1
    !ifndef NO_KILL
      nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM Jubbio.exe'
      Pop $0
      nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM Jubbio-Updater.exe'
      Pop $0
      Sleep 1200
    !endif

    Delete "$SMPROGRAMS\${SHORTCUT_NAME}.lnk"
    Delete "$DESKTOP\${SHORTCUT_NAME}.lnk"

    ; The auto start value and the link handler are removed only when they point into this folder.
    StrLen $1 "$INSTDIR"
    IntOp $1 $1 + 1
    ReadRegStr $0 HKCU "${RUN_KEY}" "${RUN_VALUE}"
    StrCpy $2 $0 $1 1
    ${If} $2 == "$INSTDIR\"
      DeleteRegValue HKCU "${RUN_KEY}" "${RUN_VALUE}"
    ${EndIf}
    ReadRegStr $0 HKCU "${PROTOCOL_KEY}\shell\open\command" ""
    StrCpy $2 $0 $1 1
    ${If} $2 == "$INSTDIR\"
      DeleteRegKey HKCU "${PROTOCOL_KEY}"
    ${EndIf}
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    DeleteRegKey HKCU "${APP_KEY}"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${EndIf}

  ; Only a folder called Jubbio or jubbio-client is removed as a whole; any other folder loses just the program's files.
  StrCpy $0 $INSTDIR "" -7
  StrCpy $1 $INSTDIR "" -14
  ${If} $0 == "\Jubbio"
  ${OrIf} $1 == "\jubbio-client"
    SetOutPath "$TEMP"
    RMDir /r "$INSTDIR"
  ${Else}
    Delete "$INSTDIR\Jubbio.exe"
    Delete "$INSTDIR\Jubbio-Updater.exe"
    Delete "$INSTDIR\Uninstall Jubbio.exe"
    SetOutPath "$TEMP"
    RMDir "$INSTDIR"
  ${EndIf}
SectionEnd
