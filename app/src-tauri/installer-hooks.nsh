; Hook dell'installer NSIS generato da Tauri (bundle.windows.nsis.installerHooks).

!macro NSIS_HOOK_POSTUNINSTALL
  ; Avvio automatico: voce scritta dal plugin autostart (crate auto-launch) con il nome del
  ; prodotto. Non viene toccata durante un aggiornamento.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
  ${EndIf}
  ; Dati dell'app (configurazione, layout): solo se l'utente ha scelto di eliminarli.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$APPDATA\ClaudeSessionManager"
  ${EndIf}
!macroend
