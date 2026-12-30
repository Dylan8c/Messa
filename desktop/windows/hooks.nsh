!include "LogicLib.nsh"

; Note: Tauri's `installer.nsi` includes this file BEFORE defining PRODUCTNAME,
; MAINBINARYNAME, MANUPRODUCTKEY, STARTMENUFOLDER, etc. Never place top-level
; `!define` directives for Tauri symbols outside `!macro ... !macroend`, or
; `makensis` will abort with "already defined" during `tauri build`.

!macro _MessaRefreshShortcutIfExists ShortcutPath
  ${If} ${FileExists} "${ShortcutPath}"
    CreateShortcut "${ShortcutPath}" "$INSTDIR\${MAINBINARYNAME}.exe"
    !ifmacrodef SetLnkAppUserModelId
      !insertmacro SetLnkAppUserModelId "${ShortcutPath}"
    !endif
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !define /ifndef PRODUCTNAME "Messa"
  !define /ifndef MANUPRODUCTKEY "Software\Messa\Messa"

  ; Migrate legacy `<= 0.7.0` custom install directories stored under
  ; `Software\mailxapp\Messa` (before `bundle.publisher` was set to `"Messa"`).
  ; Only run in non-interactive update/passive/silent modes so interactive GUI
  ; installs always honor the folder the user just chose on the Directory page.
  ${If} $UpdateMode = 1
  ${OrIf} $PassiveMode = 1
  ${OrIf} ${Silent}
    ReadRegStr $R8 SHCTX "${MANUPRODUCTKEY}" ""
    ${If} $R8 == ""
      ReadRegStr $R9 SHCTX "Software\mailxapp\${PRODUCTNAME}" ""
      ${If} $R9 != ""
      ${AndIf} ${FileExists} "$R9\*.*"
        StrCpy $INSTDIR "$R9"
        SetOutPath "$INSTDIR"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !define /ifndef MAINBINARYNAME "messa-desktop"
  !define /ifndef PRODUCTNAME "Messa"

  ; Register Messa as a selectable Default Programs email handler for `mailto:`
  ; under SHCTX (HKCU for currentUser installs) without touching the shared
  ; `Software\Classes\mailto` key.
  WriteRegStr SHCTX "Software\Classes\Messa.mailto" "" "URL:MailTo Protocol"
  WriteRegStr SHCTX "Software\Classes\Messa.mailto" "URL Protocol" ""
  WriteRegStr SHCTX "Software\Classes\Messa.mailto\DefaultIcon" "" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr SHCTX "Software\Classes\Messa.mailto\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'

  WriteRegStr SHCTX "Software\Clients\Mail\Messa" "" "Messa"
  WriteRegStr SHCTX "Software\Clients\Mail\Messa\Capabilities" "ApplicationName" "Messa"
  WriteRegStr SHCTX "Software\Clients\Mail\Messa\Capabilities" "ApplicationDescription" "The local-first, AI-native email client"
  WriteRegStr SHCTX "Software\Clients\Mail\Messa\Capabilities\URLAssociations" "mailto" "Messa.mailto"

  WriteRegStr SHCTX "Software\RegisteredApplications" "Messa" "Software\Clients\Mail\Messa\Capabilities"

  ; Clean up the obsolete pre-0.7.1 publisher install-location key so future
  ; updates read only `${MANUPRODUCTKEY}`.
  DeleteRegKey SHCTX "Software\mailxapp\${PRODUCTNAME}"
  DeleteRegKey /ifempty SHCTX "Software\mailxapp"

  ; Refresh existing shortcuts so users whose install directory changed (for
  ; example across 0.7.0 -> 0.7.1+) do not keep launching an older binary.
  ; Guarded by `${FileExists}` so deleted shortcuts are never recreated.
  SetOutPath "$INSTDIR"
  !insertmacro _MessaRefreshShortcutIfExists "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !ifdef STARTMENUFOLDER
    !if "${STARTMENUFOLDER}" != ""
      !insertmacro _MessaRefreshShortcutIfExists "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
    !endif
  !endif
  !insertmacro _MessaRefreshShortcutIfExists "$DESKTOP\${PRODUCTNAME}.lnk"

  ; Refresh existing login autostart entry (owned by `desktop/src/autostart/windows.rs`
  ; under HKCU) without touching `StartupApproved\Run`.
  ReadRegStr $R8 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "com.messa.desktop.autostart"
  ${If} $R8 != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "com.messa.desktop.autostart" '"$INSTDIR\${MAINBINARYNAME}.exe" --messa-autostart'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !define /ifndef PRODUCTNAME "Messa"

  ; Remove only Messa-owned keys; never delete the shared `Software\Classes\mailto`.
  DeleteRegValue SHCTX "Software\RegisteredApplications" "Messa"
  DeleteRegKey SHCTX "Software\Clients\Mail\Messa"
  DeleteRegKey SHCTX "Software\Classes\Messa.mailto"
  DeleteRegKey SHCTX "Software\mailxapp\${PRODUCTNAME}"
  DeleteRegKey /ifempty SHCTX "Software\mailxapp"
!macroend
