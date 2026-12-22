; CobbleMMO Network Launcher — Hooks limpios del instalador NSIS (Tauri 2)
;
; Sin PowerShell oculto, sin taskkill y sin scripts externos:
;   - Visual C++ CRT enlazado estáticamente (+crt-static) en el ejecutable.
;   - WebView2 solo se descarga desde Microsoft si falta en un Windows antiguo.
;   - Java 21, Minecraft 1.21.1, Fabric y mods se gestionan desde el propio launcher.

!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$APPDATA\CobbleMMO"
  CreateDirectory "$APPDATA\CobbleMMO\logs"
  DetailPrint "CobbleMMO Network Launcher instalado correctamente."
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; No borramos $APPDATA\CobbleMMO para conservar mundos, capturas y ajustes del jugador.
!macroend
