# CobbleMMO Network Launcher (v2.1.1 · Rust + Tauri 2)

Launcher oficial de código abierto (licencia **MIT**) para **CobbleMMO Network** (Minecraft **1.21.1**, **Fabric Loader 0.20.1**), reescrito en **Rust + Tauri 2**.

- **Web oficial:** https://incnovadittos.net
- **Descargas oficiales (Portable ZIP, MSI, Setup.exe + SHA-256):** https://github.com/DropsIZI/cobblemmo-modpack/releases/tag/launcher-v2.1.1
- **Discord oficial:** https://discord.gg/PDzhV7CnhG

Adaptado del launcher original `cobbleversemmo-launcher` (Python/PyInstaller) hacia una arquitectura moderna, nativa, ligera (~8 MB) y con auto-actualización automática de los dos mods cliente propios:
- `VexxLy/cobblemmo-client` → **`cobblemmo-client-*.jar`**
- `DropsIZI/cobblemmo-ruleta` → **`cobblemmo-ruleta-client-*.jar`** (**solo cliente**, nunca `cobblemmo-ruleta-server`)

---

## Qué incluye

- **Backend en Rust (`src-tauri/`)**:
  - Descargador asíncrono paralelo (`tokio` + `reqwest` + `rustls-tls`) con escritura atómica `.part`, reintentos automáticos y verificación SHA-256 / SHA-1.
  - Sincronización inteligente de **2 manifests**:
    - `manifests/legacy.json` — mods de terceros directo desde **Modrinth CDN** (87/97 mods!) + extras no-Modrinth en GitHub Releases.
    - `manifests/client_mods.json` — actualizado al instante por GitHub Actions cada vez que se compila `cobblemmo-client` o `cobblemmo-ruleta`. Reemplaza automáticamente versiones viejas sin borrar mods agregados por el jugador.
  - Instalador automático de **Minecraft 1.21.1**, **Fabric Loader 0.19.3** y **Java 21** oficial de Mojang (`java-runtime-delta`).
  - Login **Microsoft OAuth 2.0 + PKCE** (navegador del sistema + callback local + renovación silenciosa) y **Modo Offline (No Premium)**.
  - Renderizado nativo de skins (cabeza + cuerpo pixelado) desde Mojang o `.png` personalizado.
  - Detección real de RAM del sistema, flags G1GC optimizados, soporte de QuickPlay cuando configures la IP del servidor.
  - **Seguridad:** filtro estricto que bloquea la descarga de cualquier jar que contenga `-server` o `ruleta-server`.
- **Interfaz moderna (`src/`)**:
  - Identidad oficial de **CobbleMMO Network** (`#0b0d12` + oro `#f8c000`, fuentes `Sora`, `Figtree` y `Martian Mono` integradas en local).
  - Artes panorámicos rotativos y logo oficial tomados de `tienda-cobblemmo`.
  - Panel de **Clientes y modpack** con estado en vivo de `cobblemmo-client` y `cobblemmo-ruleta-client` y botón **Comprobar**.
  - Noticias con carrusel y lector completo (modal), panel de skin, selector de modo (`Legacy` / `Glitch`), barra de progreso con velocidad MB/s y ajustes completos.

---

## Distribución limpia (v2.1.1 — sin scripts ocultos)

A partir de la versión **2.1.1**, el launcher se compila y empaqueta de forma completamente transparente:

1. **Sin PowerShell ni `taskkill`:** se eliminó cualquier script externo o cierre forzado de procesos (`src-tauri/nsis/hooks.nsh` solo crea las carpetas `%APPDATA%\CobbleMMO\` y `%APPDATA%\CobbleMMO\logs\`).
2. **CRT estático (`+crt-static`):** no requiere instalar Visual C++ Redistributable aparte en Windows 10/11 (64 bits).
3. **WebView2 oficial bajo demanda (`downloadBootstrapper`):** no incrusta ejecutables silenciosos dentro del instalador.
4. **Tres opciones limpias:** `CobbleMMO-Launcher-Portable.zip` (recomendado), `CobbleMMO-Launcher.msi` (WiX) y `CobbleMMO-Launcher-Setup.exe` (`zlib`), acompañados de `SHA256SUMS.txt`.
5. **Java 21 (Mojang `java-runtime-delta`), Minecraft 1.21.1, Fabric Loader y mods** se descargan automáticamente en paralelo con verificación `SHA-256` al pulsar **JUGAR**.
6. **Desinstalación segura:** no borra mundos, capturas ni ajustes en `%APPDATA%\CobbleMMO\`.

---

## Cómo se compila (sin instalar Rust en tu PC)

El proyecto trae `.github/workflows/build.yml` listo para compilar el instalador **Windows `.exe` (NSIS)** y el binario portable en GitHub Actions (`windows-latest`):

1. Sube esta carpeta a un repositorio de GitHub (por ejemplo `DropsIZI/cobblemmo-launcher`).
2. *(Opcional, para login Premium)* Crea un secret **`AZURE_CLIENT_ID`** en *Settings → Secrets and variables → Actions*.
3. Ve a la pestaña **Actions** → ejecuta `build-windows` (o haz push de un tag `v2.0.0` para crear un Release automático).
4. Descarga `CobbleMMO-Launcher-Windows` desde Artifacts o Releases.

> En desarrollo local (si decides instalar Rust + Visual Studio Build Tools):
> ```bash
> npm install
> npx tauri dev      # ejecutar en vivo
> npx tauri build    # compilar .exe
> ```

---

## Cómo activar la auto-actualización de los 2 jars cliente

Como `cobblemmo-client` y `cobblemmo-ruleta` son repos **privados** (sus Artifacts piden token y expiran en 90 días), el launcher descarga desde un repo **público** de distribución: **`DropsIZI/cobblemmo-modpack`**.

### Paso 1: Crear `DropsIZI/cobblemmo-modpack` (Público)
Sube a `DropsIZI/cobblemmo-modpack`:
- `manifests/legacy.json` ← ya generado en `distribution-templates/modpack-manifests/legacy.json`
- `manifests/client_mods.json` ← ya generado en `distribution-templates/modpack-manifests/client_mods.json`
- `news.json` ← plantilla en `distribution-templates/modpack-news.example.json`
- `.github/workflows/update-client-manifest.yml` ← copiar desde `distribution-templates/cobblemmo-modpack-update-manifest.yml`

Luego ejecuta `distribution-templates/modpack-manifests/upload_extras.ps1` (requiere `gh auth login`) para subir **una sola vez** los mods que no están en Modrinth + el resourcepack + los 2 jars cliente iniciales.

### Paso 2: Crear un token fine-grained en GitHub
En GitHub → *Settings → Developer settings → Personal access tokens → Fine-grained tokens*:
- **Repository access:** *Only select repositories* → `DropsIZI/cobblemmo-modpack`
- **Permissions → Contents:** *Read and write*

Guárdalo como secret **`MODPACK_PUBLISH_TOKEN`** en:
- `VexxLy/cobblemmo-client`
- `DropsIZI/cobblemmo-ruleta`

### Paso 3: Añadir los steps de publicación en los 2 workflows
- Copia el bloque de `distribution-templates/cobblemmo-client-publish-jar.yml` al final del job `build` en `VexxLy/cobblemmo-client/.github/workflows/build.yml`.
- Copia el bloque de `distribution-templates/cobblemmo-ruleta-publish-jar.yml` al final del job `build` en `DropsIZI/cobblemmo-ruleta/.github/workflows/build.yml`.

A partir de ese momento: **cada push a `main` en cualquiera de los 2 repos compila el jar → lo sube al release `client-latest` (solo el jar cliente) → actualiza `manifests/client_mods.json` con su SHA-256 → todos los jugadores lo descargan automáticamente al abrir el launcher o pulsar JUGAR.**

---

## Actualizar mods de terceros en el futuro

Cuando actualices mods en tu perfil `CobbleMMO 1.1.1` de Modrinth App:
```bash
python tools/generate_manifest.py --version 1.1.2
```
Esto regenera `legacy.json`, `client_mods.json` y `upload_extras.ps1` resolviendo automáticamente los mods que estén en Modrinth CDN.

---

## Licencia

Distribuido bajo la licencia **MIT**. Consulta el archivo [LICENSE](LICENSE) para más detalles.
