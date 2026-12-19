; CobbleMMO Network Launcher — Hooks del instalador NSIS (Tauri 2)
;
; Requisitos instalados automáticamente:
;   1. Microsoft Edge WebView2 Runtime (vía webviewInstallMode: embedBootstrapper + silent)
;   2. Microsoft Visual C++ Redistributable 2015-2022 (x64) — solo si falta en el PC
;   3. Java 21 (Mojang java-runtime-delta), Minecraft 1.21.1, Fabric 0.19.3 y mods:
;      se descargan automáticamente la primera vez que el jugador pulsa JUGAR.

!macro NSIS_HOOK_PREINSTALL
  ; 1. Cerrar instancia previa del launcher si está abierta (evita archivo bloqueado)
  ExecWait 'cmd /C taskkill /F /IM cobblemmo-launcher.exe >NUL 2>&1'

  ; 2. Comprobar Visual C++ Redistributable 2015-2022 (x64) en registro de 64 bits
  SetRegView 64
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  SetRegView lastused

  ${If} $0 != 1
    DetailPrint "Instalando Microsoft Visual C++ Redistributable (x64)..."
    InitPluginsDir
    File "/oname=$PLUGINSDIR\cobblemmo-prereqs.ps1" "${__FILEDIR__}\..\..\..\..\nsis\install-prereqs.ps1"
    ExecWait 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$PLUGINSDIR\cobblemmo-prereqs.ps1"' $1
    ${If} $1 != 0
      MessageBox MB_ICONEXCLAMATION|MB_OK "No se pudo instalar automáticamente Visual C++ Redistributable (x64).$\r$\n$\r$\nSi el launcher no abre, descárgalo desde:$\r$\nhttps://aka.ms/vs/17/release/vc_redist.x64.exe"
    ${EndIf}
  ${Else}
    DetailPrint "Visual C++ Redistributable (x64) ya está instalado."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Asegurar carpetas de datos y logs del usuario
  CreateDirectory "$APPDATA\CobbleMMO"
  CreateDirectory "$APPDATA\CobbleMMO\logs"
  DetailPrint "CobbleMMO Network Launcher instalado correctamente."
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Cerrar launcher antes de desinstalar
  ExecWait 'cmd /C taskkill /F /IM cobblemmo-launcher.exe >NUL 2>&1'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; No borramos $APPDATA\CobbleMMO para conservar mundos, capturas y ajustes del jugador.
!macroend
