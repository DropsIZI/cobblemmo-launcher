use crate::auth::AuthCreds;
use crate::config::APP_VERSION;
use crate::downloader::{download_batch, download_one, DownloadTask};
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn current_os_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x64"
    }
}

fn cp_sep() -> &'static str {
    if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    }
}

fn rules_allow(rules: Option<&Value>) -> bool {
    let Some(arr) = rules.and_then(|v| v.as_array()) else {
        return true;
    };
    if arr.is_empty() {
        return true;
    }
    let os_name = current_os_name();
    let arch = current_os_arch();
    let mut allowed = false;
    for rule in arr {
        let action = rule
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("allow");
        let mut matches = true;
        if let Some(os) = rule.get("os") {
            if let Some(name) = os.get("name").and_then(|v| v.as_str()) {
                if name != os_name {
                    matches = false;
                }
            }
            if let Some(r_arch) = os.get("arch").and_then(|v| v.as_str()) {
                if r_arch != arch && !(r_arch == "x86_64" && arch == "x64") {
                    matches = false;
                }
            }
        }
        if let Some(features) = rule.get("features").and_then(|v| v.as_object()) {
            // Skip demo/quickplay/custom_resolution optional rules
            if features.values().any(|v| v.as_bool() == Some(true)) {
                matches = false;
            }
        }
        if matches {
            allowed = action == "allow";
        }
    }
    allowed
}

/// Converts a Maven coordinate `group:artifact:version[:classifier]` to a relative path.
fn maven_to_path(coord: &str) -> Option<String> {
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let filename = if parts.len() >= 4 {
        format!("{}-{}-{}.jar", artifact, version, parts[3])
    } else {
        format!("{}-{}.jar", artifact, version)
    };
    Some(format!("{}/{}/{}/{}", group, artifact, version, filename))
}

fn find_bundled_java(mc_dir: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    };
    let candidates = [
        mc_dir
            .join("runtime")
            .join("java-runtime-delta")
            .join("windows-x64")
            .join("java-runtime-delta")
            .join("bin")
            .join(exe_name),
        mc_dir
            .join("runtime")
            .join("java-runtime-delta")
            .join("windows")
            .join("java-runtime-delta")
            .join("bin")
            .join(exe_name),
        mc_dir
            .join("runtime")
            .join("java-runtime-delta")
            .join("linux")
            .join("java-runtime-delta")
            .join("bin")
            .join(exe_name),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn check_java_major(java_bin: &str) -> Option<u32> {
    let mut cmd = Command::new(java_bin);
    cmd.arg("-version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let quote_start = text.find('"')? + 1;
    let quote_end = text[quote_start..].find('"')? + quote_start;
    let ver = &text[quote_start..quote_end];
    let first = ver.split('.').next()?;
    first.parse::<u32>().ok()
}

pub fn detect_java(mc_dir: &Path, user_override: &str) -> Option<PathBuf> {
    if !user_override.trim().is_empty() {
        let p = PathBuf::from(user_override.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(p) = find_bundled_java(mc_dir) {
        return Some(p);
    }
    if let Some(major) = check_java_major("java") {
        if major >= 21 {
            return Some(PathBuf::from("java"));
        }
    }
    None
}

/// Ensures Mojang's Java 21 runtime (`java-runtime-delta`) is installed.
pub async fn ensure_java21<F>(
    client: &Client,
    mc_dir: &Path,
    user_override: &str,
    cancel: Arc<AtomicBool>,
    on_status: F,
) -> Result<PathBuf, String>
where
    F: Fn(f64, String) + Send + Sync + Clone + 'static,
{
    if let Some(j) = detect_java(mc_dir, user_override) {
        return Ok(j);
    }

    on_status(80.0, "Descargando Java 21 (Mojang Runtime)…".to_string());
    let all_url = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
    let all: Value = client
        .get(all_url)
        .send()
        .await
        .map_err(|e| format!("Java manifest error: {}", e))?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let platform_key = if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            "windows-arm64"
        } else {
            "windows-x64"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "mac-os-arm64"
        } else {
            "mac-os"
        }
    } else {
        "linux"
    };

    let rt_manifest_url = all
        .pointer(&format!("/{}/java-runtime-delta/0/manifest/url", platform_key))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "No se encontró Java 21 para esta plataforma.".to_string())?;

    let rt_manifest: Value = client
        .get(rt_manifest_url)
        .send()
        .await
        .map_err(|e| format!("Java runtime manifest error: {}", e))?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let runtime_root = mc_dir
        .join("runtime")
        .join("java-runtime-delta")
        .join(platform_key)
        .join("java-runtime-delta");

    let mut tasks = Vec::new();
    if let Some(files) = rt_manifest.get("files").and_then(|v| v.as_object()) {
        for (rel, info) in files {
            let kind = info.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let dest = runtime_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if kind == "directory" {
                let _ = fs::create_dir_all(&dest);
                continue;
            }
            if kind == "file" {
                let Some(raw) = info.pointer("/downloads/raw") else {
                    continue;
                };
                let Some(url) = raw.get("url").and_then(|v| v.as_str()) else {
                    continue;
                };
                let size = raw.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let sha1 = raw
                    .get("sha1")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if dest.exists() && dest.metadata().map(|m| m.len()).unwrap_or(0) == size && size > 0 {
                    continue;
                }
                tasks.push(DownloadTask {
                    label: rel.clone(),
                    url: url.to_string(),
                    dest,
                    size,
                    sha256: None,
                    sha1,
                });
            }
        }
    }

    if !tasks.is_empty() {
        let on_st = on_status.clone();
        let errs = download_batch(client, tasks, 12, cancel, move |p| {
            let pct = 80.0 + (p.done_files as f64 / p.total_files.max(1) as f64) * 16.0;
            on_st(
                pct,
                format!("Java 21: {}/{} archivos", p.done_files, p.total_files),
            );
        })
        .await;
        if !errs.is_empty() {
            return Err(format!("Falló la descarga de Java 21 ({} archivos).", errs.len()));
        }
    }

    find_bundled_java(mc_dir)
        .ok_or_else(|| "Java 21 se descargó pero no se encontró java.exe.".to_string())
}

/// Ensures vanilla Minecraft, assets, libraries, and Fabric Loader are installed.
/// Returns the Fabric version ID (e.g. `fabric-loader-0.19.3-1.21.1`).
pub async fn ensure_minecraft_and_fabric<F>(
    client: &Client,
    mc_dir: &Path,
    mc_version: &str,
    fabric_loader: &str,
    cancel: Arc<AtomicBool>,
    on_status: F,
) -> Result<String, String>
where
    F: Fn(f64, String) + Send + Sync + Clone + 'static,
{
    let versions_dir = mc_dir.join("versions");
    let libs_dir = mc_dir.join("libraries");
    let assets_dir = mc_dir.join("assets");
    fs::create_dir_all(&versions_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&libs_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;

    // 1. Vanilla version JSON
    let mc_ver_dir = versions_dir.join(mc_version);
    let mc_json_path = mc_ver_dir.join(format!("{}.json", mc_version));
    let mc_json: Value = if mc_json_path.exists() {
        serde_json::from_str(&fs::read_to_string(&mc_json_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?
    } else {
        on_status(40.0, format!("Obteniendo metadata de Minecraft {}…", mc_version));
        let manifest: Value = client
            .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
            .send()
            .await
            .map_err(|e| format!("Error Mojang manifest: {}", e))?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        let ver_url = manifest
            .get("versions")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|v| v.get("id").and_then(|x| x.as_str()) == Some(mc_version))
            })
            .and_then(|v| v.get("url").and_then(|x| x.as_str()))
            .ok_or_else(|| format!("Versión {} no encontrada en Mojang.", mc_version))?;
        let val: Value = client
            .get(ver_url)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        fs::create_dir_all(&mc_ver_dir).map_err(|e| e.to_string())?;
        fs::write(&mc_json_path, serde_json::to_string_pretty(&val).unwrap())
            .map_err(|e| e.to_string())?;
        val
    };

    // 2. Vanilla client JAR
    let client_jar = mc_ver_dir.join(format!("{}.jar", mc_version));
    if let Some(dl) = mc_json.pointer("/downloads/client") {
        let size = dl.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let need = !client_jar.exists()
            || (size > 0 && client_jar.metadata().map(|m| m.len()).unwrap_or(0) != size);
        if need {
            on_status(44.0, format!("Descargando Minecraft {}.jar…", mc_version));
            let task = DownloadTask {
                label: format!("{}.jar", mc_version),
                url: dl["url"].as_str().unwrap_or("").to_string(),
                dest: client_jar.clone(),
                size,
                sha256: None,
                sha1: dl.get("sha1").and_then(|v| v.as_str()).map(|s| s.to_string()),
            };
            download_one(client, &task, &cancel, None).await?;
        }
    }

    // 3. Vanilla libraries
    let mut lib_tasks = Vec::new();
    let natives_dir = mc_ver_dir.join("natives");
    fs::create_dir_all(&natives_dir).map_err(|e| e.to_string())?;
    let mut native_jars = Vec::new();

    if let Some(libs) = mc_json.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            if !rules_allow(lib.get("rules")) {
                continue;
            }
            if let Some(art) = lib.pointer("/downloads/artifact") {
                let Some(rel) = art.get("path").and_then(|v| v.as_str()) else {
                    continue;
                };
                let dest = libs_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                let size = art.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let is_native = rel.contains("natives-");
                if is_native {
                    native_jars.push(dest.clone());
                }
                if dest.exists() && (size == 0 || dest.metadata().map(|m| m.len()).unwrap_or(0) == size)
                {
                    continue;
                }
                lib_tasks.push(DownloadTask {
                    label: rel.to_string(),
                    url: art.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    dest,
                    size,
                    sha256: None,
                    sha1: art.get("sha1").and_then(|v| v.as_str()).map(|s| s.to_string()),
                });
            }
        }
    }

    // 4. Assets index & assets
    let mut asset_tasks = Vec::new();
    if let Some(ai) = mc_json.get("assetIndex") {
        let index_id = ai.get("id").and_then(|v| v.as_str()).unwrap_or("17");
        let index_path = assets_dir.join("indexes").join(format!("{}.json", index_id));
        if !index_path.exists() {
            let task = DownloadTask {
                label: format!("assets/{}.json", index_id),
                url: ai.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                dest: index_path.clone(),
                size: ai.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                sha256: None,
                sha1: ai.get("sha1").and_then(|v| v.as_str()).map(|s| s.to_string()),
            };
            download_one(client, &task, &cancel, None).await?;
        }
        if let Ok(raw) = fs::read_to_string(&index_path) {
            if let Ok(idx_json) = serde_json::from_str::<Value>(&raw) {
                if let Some(objs) = idx_json.get("objects").and_then(|v| v.as_object()) {
                    for (name, obj) in objs {
                        let Some(hash) = obj.get("hash").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        if hash.len() < 2 {
                            continue;
                        }
                        let prefix = &hash[..2];
                        let dest = assets_dir.join("objects").join(prefix).join(hash);
                        let size = obj.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                        if dest.exists() && (size == 0 || dest.metadata().map(|m| m.len()).unwrap_or(0) == size) {
                            continue;
                        }
                        asset_tasks.push(DownloadTask {
                            label: name.clone(),
                            url: format!(
                                "https://resources.download.minecraft.net/{}/{}",
                                prefix, hash
                            ),
                            dest,
                            size,
                            sha256: None,
                            sha1: Some(hash.to_string()),
                        });
                    }
                }
            }
        }
    }

    // 5. Fabric Loader profile JSON + libraries
    let fab_id = format!("fabric-loader-{}-{}", fabric_loader, mc_version);
    let fab_dir = versions_dir.join(&fab_id);
    let fab_json_path = fab_dir.join(format!("{}.json", fab_id));
    let fab_json: Value = if fab_json_path.exists() {
        serde_json::from_str(&fs::read_to_string(&fab_json_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?
    } else {
        on_status(48.0, format!("Obteniendo Fabric Loader {}…", fabric_loader));
        let url = format!(
            "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
            mc_version, fabric_loader
        );
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Error Fabric Meta: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("Fabric {} para MC {} no disponible.", fabric_loader, mc_version));
        }
        let val: Value = resp.json().await.map_err(|e| e.to_string())?;
        fs::create_dir_all(&fab_dir).map_err(|e| e.to_string())?;
        fs::write(&fab_json_path, serde_json::to_string_pretty(&val).unwrap())
            .map_err(|e| e.to_string())?;
        val
    };

    if let Some(libs) = fab_json.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            let Some(name) = lib.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(rel) = maven_to_path(name) else {
                continue;
            };
            let base = lib
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("https://maven.fabricmc.net/");
            let full_url = if base.ends_with('/') {
                format!("{}{}", base, rel)
            } else {
                format!("{}/{}", base, rel)
            };
            let dest = libs_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if dest.exists() {
                continue;
            }
            lib_tasks.push(DownloadTask {
                label: name.to_string(),
                url: full_url,
                dest,
                size: 0,
                sha256: None,
                sha1: None,
            });
        }
    }

    // Download libraries
    if !lib_tasks.is_empty() {
        let total = lib_tasks.len();
        let on_lib = on_status.clone();
        let errs = download_batch(client, lib_tasks, 12, cancel.clone(), move |p| {
            let pct = 50.0 + (p.done_files as f64 / total.max(1) as f64) * 14.0;
            on_lib(
                pct,
                format!("Librerías: {}/{}", p.done_files, p.total_files),
            );
        })
        .await;
        if !errs.is_empty() {
            return Err(format!("Error descargando {} librerías.", errs.len()));
        }
    }

    // Extract native DLLs/SOs from native jars if any
    for nj in native_jars {
        if nj.exists() {
            let _ = extract_natives(&nj, &natives_dir);
        }
    }

    // Download assets
    if !asset_tasks.is_empty() {
        let total = asset_tasks.len();
        let on_asset = on_status.clone();
        let errs = download_batch(client, asset_tasks, 20, cancel, move |p| {
            let pct = 64.0 + (p.done_files as f64 / total.max(1) as f64) * 16.0;
            on_asset(
                pct,
                format!("Assets de Minecraft: {}/{}", p.done_files, p.total_files),
            );
        })
        .await;
        if !errs.is_empty() {
            return Err(format!("Error descargando {} assets.", errs.len()));
        }
    }

    Ok(fab_id)
}

fn extract_natives(jar: &Path, dest: &Path) -> io::Result<()> {
    let f = File::open(jar)?;
    let mut zip = zip::ZipArchive::new(f).map_err(io::Error::other)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(io::Error::other)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let s = name.to_string_lossy();
        if s.starts_with("META-INF") || entry.is_dir() {
            continue;
        }
        if s.ends_with(".dll") || s.ends_with(".so") || s.ends_with(".dylib") {
            let out_path = dest.join(name.file_name().unwrap_or_default());
            if !out_path.exists() {
                let mut out_file = File::create(out_path)?;
                io::copy(&mut entry, &mut out_file)?;
            }
        }
    }
    Ok(())
}

pub fn build_and_spawn(
    mc_dir: &Path,
    game_dir: &Path,
    mc_version: &str,
    fab_id: &str,
    java_path: &Path,
    ram_gb: u32,
    jvm_extra_args: &str,
    creds: &AuthCreds,
    server_host: &str,
    server_port: u16,
) -> Result<Child, String> {
    let versions_dir = mc_dir.join("versions");
    let libs_dir = mc_dir.join("libraries");
    let assets_dir = mc_dir.join("assets");
    let mc_ver_dir = versions_dir.join(mc_version);

    let mc_json: Value = serde_json::from_str(
        &fs::read_to_string(mc_ver_dir.join(format!("{}.json", mc_version)))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let fab_json: Value = serde_json::from_str(
        &fs::read_to_string(versions_dir.join(fab_id).join(format!("{}.json", fab_id)))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Collect classpath: Fabric libs first, then Vanilla libs (dedup by group:artifact), then client jar
    let mut cp_entries: Vec<String> = Vec::new();
    let mut seen_artifacts: HashSet<String> = HashSet::new();

    if let Some(libs) = fab_json.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            if let Some(name) = lib.get("name").and_then(|v| v.as_str()) {
                let parts: Vec<&str> = name.split(':').collect();
                if parts.len() >= 2 {
                    seen_artifacts.insert(format!("{}:{}", parts[0], parts[1]));
                }
                if let Some(rel) = maven_to_path(name) {
                    let p = libs_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                    if p.exists() {
                        cp_entries.push(p.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    if let Some(libs) = mc_json.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            if !rules_allow(lib.get("rules")) {
                continue;
            }
            if let Some(name) = lib.get("name").and_then(|v| v.as_str()) {
                let parts: Vec<&str> = name.split(':').collect();
                if parts.len() >= 2 {
                    let ga = format!("{}:{}", parts[0], parts[1]);
                    // Keep distinct classifiers (e.g. natives)
                    let key = if parts.len() >= 4 {
                        format!("{}:{}", ga, parts[3])
                    } else {
                        ga
                    };
                    if seen_artifacts.contains(&key) {
                        continue;
                    }
                }
            }
            if let Some(rel) = lib.pointer("/downloads/artifact/path").and_then(|v| v.as_str()) {
                let p = libs_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                if p.exists() {
                    cp_entries.push(p.to_string_lossy().to_string());
                }
            }
        }
    }
    let client_jar = mc_ver_dir.join(format!("{}.jar", mc_version));
    cp_entries.push(client_jar.to_string_lossy().to_string());
    let classpath = cp_entries.join(cp_sep());

    let natives_dir = mc_ver_dir.join("natives");
    let asset_index = mc_json
        .pointer("/assetIndex/id")
        .and_then(|v| v.as_str())
        .unwrap_or("17");
    let main_class = fab_json
        .get("mainClass")
        .and_then(|v| v.as_str())
        .unwrap_or("net.fabricmc.loader.impl.launch.knot.KnotClient");

    let replace_vars = |s: &str| -> String {
        s.replace("${auth_player_name}", &creds.username)
            .replace("${version_name}", fab_id)
            .replace("${game_directory}", &game_dir.to_string_lossy())
            .replace("${assets_root}", &assets_dir.to_string_lossy())
            .replace("${assets_index_name}", asset_index)
            .replace("${auth_uuid}", &creds.uuid)
            .replace("${auth_access_token}", &creds.token)
            .replace("${clientid}", "0")
            .replace("${auth_xuid}", "0")
            .replace("${user_type}", &creds.user_type)
            .replace("${version_type}", "release")
            .replace("${natives_directory}", &natives_dir.to_string_lossy())
            .replace("${launcher_name}", "CobbleMMO Launcher")
            .replace("${launcher_version}", APP_VERSION)
            .replace("${classpath}", &classpath)
            .replace("${classpath_separator}", cp_sep())
            .replace("${library_directory}", &libs_dir.to_string_lossy())
    };

    let mut args: Vec<String> = vec![
        format!("-Xmx{}G", ram_gb.max(2)),
        format!("-Xms{}G", (ram_gb / 2).clamp(1, 4)),
        "-XX:+UseG1GC".to_string(),
        "-XX:+ParallelRefProcEnabled".to_string(),
        "-XX:MaxGCPauseMillis=200".to_string(),
        "-XX:+UnlockExperimentalVMOptions".to_string(),
        "-XX:+DisableExplicitGC".to_string(),
        "-XX:G1NewSizePercent=30".to_string(),
        "-XX:G1MaxNewSizePercent=40".to_string(),
        "-XX:G1HeapRegionSize=8M".to_string(),
        "-XX:G1ReservePercent=20".to_string(),
        "-XX:G1HeapWastePercent=5".to_string(),
        "-XX:G1MixedGCCountTarget=4".to_string(),
        "-XX:InitiatingHeapOccupancyPercent=15".to_string(),
        "-XX:+AlwaysPreTouch".to_string(),
        "-Dfml.readTimeout=120".to_string(),
    ];

    for extra in jvm_extra_args.split_whitespace() {
        args.push(extra.to_string());
    }

    // JVM args from vanilla + fabric JSON
    for src in [&mc_json, &fab_json] {
        if let Some(jvm_arr) = src.pointer("/arguments/jvm").and_then(|v| v.as_array()) {
            for item in jvm_arr {
                if let Some(s) = item.as_str() {
                    args.push(replace_vars(s));
                } else if rules_allow(item.get("rules")) {
                    if let Some(v) = item.get("value") {
                        if let Some(s) = v.as_str() {
                            args.push(replace_vars(s));
                        } else if let Some(list) = v.as_array() {
                            for el in list {
                                if let Some(s) = el.as_str() {
                                    args.push(replace_vars(s));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    args.push(main_class.to_string());

    // Game args from vanilla + fabric JSON
    for src in [&mc_json, &fab_json] {
        if let Some(game_arr) = src.pointer("/arguments/game").and_then(|v| v.as_array()) {
            for item in game_arr {
                if let Some(s) = item.as_str() {
                    args.push(replace_vars(s));
                } else if rules_allow(item.get("rules")) {
                    if let Some(v) = item.get("value") {
                        if let Some(s) = v.as_str() {
                            args.push(replace_vars(s));
                        } else if let Some(list) = v.as_array() {
                            for el in list {
                                if let Some(s) = el.as_str() {
                                    args.push(replace_vars(s));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Optional quick-play multiplayer connect if IP is configured
    if !server_host.trim().is_empty() {
        let addr = if server_port == 25565 || server_port == 0 {
            server_host.trim().to_string()
        } else {
            format!("{}:{}", server_host.trim(), server_port)
        };
        args.push("--quickPlayMultiplayer".to_string());
        args.push(addr);
    }

    let mut cmd = Command::new(java_path);
    cmd.args(&args)
        .current_dir(game_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.spawn()
        .map_err(|e| format!("No se pudo iniciar Minecraft (Java): {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_coordinates_convert_correctly() {
        assert_eq!(
            maven_to_path("net.fabricmc:fabric-loader:0.19.3"),
            Some("net/fabricmc/fabric-loader/0.19.3/fabric-loader-0.19.3.jar".to_string())
        );
        assert_eq!(
            maven_to_path("org.lwjgl:lwjgl:3.3.3:natives-windows"),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar".to_string())
        );
        assert!(maven_to_path("invalid").is_none());
    }

    #[test]
    fn rules_evaluation_works_on_host_os() {
        assert!(rules_allow(None));
        let deny_other = serde_json::json!([
            { "action": "allow", "os": { "name": "nonexistent_os" } }
        ]);
        assert!(!rules_allow(Some(&deny_other)));
        let allow_host = serde_json::json!([
            { "action": "allow", "os": { "name": current_os_name() } }
        ]);
        assert!(rules_allow(Some(&allow_host)));
    }
}
