; What PugPlay's installer does differently from Tauri's.
; Every name comes from the config, so a test build with another product name
; and identifier shares nothing with a real installation.

!include LogicLib.nsh

; Playtime, settings and covers. Tauri would install into this same folder.
!define DATADIR "$LOCALAPPDATA\${PRODUCTNAME}"
!define APPDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

; The autostart command from before, if it was on
Var AutostartBefore
; Whether there was a desktop shortcut before
Var DesktopBefore

; Asks a running copy to quit as from its tray menu, which saves the session,
; and waits until it's gone. Works for a copy in any folder.
!macro QuitRunning exe
  !define ID ${__LINE__}
  StrCpy $1 0
  ${Do}
    ; The app holds this while it runs
    System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "${BUNDLEID}-sim") p .r0'
    ${If} $0 P= 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
    ${If} $1 = 0
      DetailPrint "Closing ${PRODUCTNAME}"
      ExecWait '"${exe}" --quit'
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > 100
      SetErrorLevel 1
      IfSilent quiet_${ID}
      MessageBox MB_ICONEXCLAMATION "${PRODUCTNAME} is still running. Choose Quit in its tray menu, then try again."
      quiet_${ID}:
      Abort "${PRODUCTNAME} is still running. Nothing was changed."
    ${EndIf}
    Sleep 200
  ${Loop}
  ${If} $1 > 0
    ; Windows lets go of its files a moment later
    Sleep 500
  ${EndIf}
  !undef ID
!macroend

; Not about the finish page only: this is the first place where the names above are known.
!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED

  Function RememberBefore
    ReadRegStr $AutostartBefore HKCU "${RUNKEY}" "${PRODUCTNAME}"
    StrCpy $DesktopBefore 0
    ${If} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
      StrCpy $DesktopBefore 1
    ${EndIf}
  FunctionEnd

  Function PugPlayGuiInit
    Call RememberBefore
    ${If} $INSTDIR == "${DATADIR}"
      StrCpy $INSTDIR "${APPDIR}"
    ${EndIf}
    ; Over another version, suggest replacing it and not uninstalling it first
    ReadRegStr $0 HKCU "${UNINSTKEY}" "DisplayVersion"
    ${If} $0 != ""
    ${AndIf} $0 != "${VERSION}"
      StrCpy $ReinstallPageCheck 2
    ${EndIf}
  FunctionEnd
!macroend
!define MUI_CUSTOMFUNCTION_GUIINIT PugPlayGuiInit

!macro NSIS_HOOK_PREINSTALL
  ${If} ${Silent}
    Call RememberBefore
  ${EndIf}
  ; Never into the folder with the playtime, however it was chosen
  ${If} $INSTDIR == "${DATADIR}"
    StrCpy $INSTDIR "${APPDIR}"
    SetOutPath $INSTDIR
    RMDir "${DATADIR}" ; only if it is empty
  ${EndIf}

  ; The new program does the asking, as an old one may be anywhere
  InitPluginsDir
  SetOutPath $PLUGINSDIR
  File "/oname=quit.exe" "${MAINBINARYSRCPATH}"
  !insertmacro QuitRunning "$PLUGINSDIR\quit.exe"
  SetOutPath $INSTDIR
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Autostart stays on or off, but always starts this copy
  ${If} $AutostartBefore != ""
    WriteRegStr HKCU "${RUNKEY}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tray'
  ${EndIf}
  ; Without a window nobody was asked about a desktop shortcut
  ${If} $DesktopBefore = 0
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro QuitRunning "$INSTDIR\${MAINBINARYNAME}.exe"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Only what PugPlay made, in case something else was put in its folder
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Delete "${DATADIR}\pugplay*.db"
    Delete "${DATADIR}\pugplay*.db-wal"
    Delete "${DATADIR}\pugplay*.db-shm"
    RMDir /r "${DATADIR}\covers"
    RMDir /r "${DATADIR}\plugins"
    RMDir "${DATADIR}"
    System::Call 'advapi32::CredDeleteW(w "${PRODUCTNAME} SteamGridDB key", i 1, i 0)'
  ${EndIf}
!macroend
