; Custom NSIS hooks for LUNA Focus Fader
; - Skips the "Choose Start Menu Folder" page (by leaving tauri.conf.json startMenuFolder unset)
; - Always creates/removes the Start Menu shortcut inside "$SMPROGRAMS\LUNA\"

!macro NSIS_HOOK_POSTINSTALL
  ; Remove root Start Menu shortcut created by default Tauri template
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"

  ${If} $UpdateMode <> 1
  ${AndIf} $NoShortcutMode <> 1
    CreateDirectory "$SMPROGRAMS\LUNA"
    CreateShortcut "$SMPROGRAMS\LUNA\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\LUNA\${PRODUCTNAME}.lnk"
    CreateShortcut "$SMPROGRAMS\LUNA\Uninstall ${PRODUCTNAME}.lnk" "$INSTDIR\uninstall.exe"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro IsShortcutTarget "$SMPROGRAMS\LUNA\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\LUNA\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\LUNA\${PRODUCTNAME}.lnk"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\LUNA\Uninstall ${PRODUCTNAME}.lnk" "$INSTDIR\uninstall.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      Delete "$SMPROGRAMS\LUNA\Uninstall ${PRODUCTNAME}.lnk"
    ${EndIf}
    RMDir "$SMPROGRAMS\LUNA"
  ${EndIf}
!macroend
