# Sube los mods no-Modrinth y los 2 jars cliente iniciales a GitHub Releases.
# Requisito: gh auth login
$REPO = "DropsIZI/cobblemmo-modpack"

gh release create "modpack-extras" --title "Modpack Extras" --notes "Mods y recursos no disponibles en Modrinth CDN" --repo $REPO 2>$null
gh release create "client-latest" --title "Client Mods (Latest)" --notes "Jars cliente auto-actualizados por GitHub Actions" --repo $REPO 2>$null

Write-Host "Subiendo 8 archivo(s) a modpack-extras..."
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\diorama-0.13.0+1.21-1.21.1.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-chunks-fabric-2101.1.25.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-essentials-fabric-2101.1.10.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-library-fabric-2101.1.41.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-quests-fabric-2101.1.41.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-teams-fabric-2101.1.12.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\ftb-xmod-compat-fabric-21.1.15.jar" --clobber --repo $REPO
gh release upload "modpack-extras" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\JeiTweaker-fabric-1.21.1-8.0.jar" --clobber --repo $REPO

Write-Host "Subiendo 2 jar(s) cliente a client-latest..."
gh release upload "client-latest" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\cobblemmo-client-1.0.0.jar" --clobber --repo $REPO
gh release upload "client-latest" "C:\Users\padro\AppData\Roaming\ModrinthApp\profiles\CobbleMMO 1.1.1\mods\cobblemmo-ruleta-client-1.0.0.jar" --clobber --repo $REPO
Write-Host "Listo!"
