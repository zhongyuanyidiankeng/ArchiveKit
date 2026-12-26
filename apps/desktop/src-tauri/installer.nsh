; Run in the installing user's context. Do not remove the executable if
; Explorer registration could not be cleaned up.
!macro ArchiveKitShell action
  Push $0
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" ${action}' $0
  IfErrors shell_failed
  IntCmp $0 0 shell_done
  shell_failed:
    Pop $0
    SetErrorLevel 1
    Abort "ArchiveKit ${action} failed."
  shell_done:
    Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro ArchiveKitShell "--register-shell"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Tauri's normal check runs after this hook. Let the user cancel while
  ; the original menu entries are still intact. Keep Tauri's final recheck.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro ArchiveKitShell "--unregister-shell"
!macroend

; Tauri remembers the installation path even after a normal uninstall.
; Forget only this install's metadata, never the user's application data.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    Push $0
    ReadRegStr $0 SHCTX "${MANUPRODUCTKEY}" ""
    ${If} $0 == $INSTDIR
      DeleteRegValue SHCTX "${MANUPRODUCTKEY}" ""
      DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
      DeleteRegKey /ifempty SHCTX "${MANUPRODUCTKEY}"
      DeleteRegKey /ifempty SHCTX "${MANUKEY}"
    ${EndIf}
    Pop $0
    ClearErrors
  ${EndIf}
!macroend
