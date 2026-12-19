use crate::config::{
    github_api_raw_url, github_raw_url, DEFAULT_FABRIC_LOADER, DEFAULT_MC_VERSION, MANAGED_FILE,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    /// Logical mod slot ID (e.g. "cobblemmo-client", "cobblemmo-ruleta-client") used
    /// so auto-updated jars replace older filenames cleanly.
    #[serde(default)]
    pub id: Option<String>,
    /// Relative path inside the instance folder, e.g. "mods/cobblemmo-client-1.0.0.jar"
    pub path: String,
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    /// Optional source tag: "modrinth" | "release" | "client" | "config" | "extra"
    #[serde(default)]
    pub source: Option<String>,
    /// Optional commit SHA or version label for client mods
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModpackManifest {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_mc_ver")]
    pub minecraft_version: String,
    #[serde(default = "default_loader")]
    pub fabric_loader: String,
    #[serde(default)]
    pub server_host: String,
    #[serde(default = "default_port")]
    pub server_port: u16,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub files: Vec<ManifestFile>,
}

fn default_mc_ver() -> String {
    DEFAULT_MC_VERSION.to_string()
}
fn default_loader() -> String {
    DEFAULT_FABRIC_LOADER.to_string()
}
fn default_port() -> u16 {
    25565
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientModsManifest {
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub mods: Vec<ManifestFile>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientModStatus {
    pub id: String,
    pub filename: String,
    pub version: String,
    pub updated_at: String,
    pub size: u64,
    pub installed: bool,
    pub up_to_date: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub ok: bool,
    pub offline_fallback: bool,
    pub message: String,
    pub modpack_version: String,
    pub minecraft_version: String,
    pub fabric_loader: String,
    pub server_host: String,
    pub server_port: u16,
    pub total_files: usize,
    pub pending_count: usize,
    pub pending_bytes: u64,
    pub client_mods: Vec<ClientModStatus>,
}

/// Validates that a manifest relative path cannot escape the instance directory.
pub fn safe_rel_path(rel: &str) -> Option<PathBuf> {
    let normalized = rel.replace('\\', "/");
    if normalized.starts_with('/') || normalized.is_empty() {
        return None;
    }
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(c) => clean.push(c),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        return None;
    }
    Some(clean)
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn is_user_config(path: &str) -> bool {
    path.starts_with("config/") || path == "options.txt"
}

/// Fetches JSON preferring GitHub API raw (no CDN cache lag -> instant mod updates)
/// and falling back to raw.githubusercontent.com.
pub async fn fetch_github_json<T: for<'de> Deserialize<'de>>(
    client: &Client,
    repo_path: &str,
) -> Result<T, String> {
    let api_url = github_api_raw_url(repo_path);
    let raw_url = github_raw_url(repo_path);

    let mut last_err = String::new();
    for (url, is_api) in [(&api_url, true), (&raw_url, false)] {
        let mut req = client
            .get(url)
            .header("User-Agent", "CobbleMMO-Launcher/2.0")
            .header("Cache-Control", "no-cache");
        if is_api {
            req = req.header("Accept", "application/vnd.github.raw+json");
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<T>().await {
                Ok(parsed) => return Ok(parsed),
                Err(e) => last_err = format!("JSON inválido en {}: {}", repo_path, e),
            },
            Ok(resp) => {
                last_err = format!("HTTP {} en {}", resp.status(), repo_path);
            }
            Err(e) => {
                last_err = format!("Error de red en {}: {}", repo_path, e);
            }
        }
    }
    Err(last_err)
}

/// Infers a logical mod slot ID from a manifest entry so updated jars with new version
/// numbers replace the previous jar instead of leaving duplicates in mods/.
pub fn inferred_slot_id(entry: &ManifestFile) -> Option<String> {
    if let Some(id) = &entry.id {
        if !id.is_empty() {
            return Some(id.clone());
        }
    }
    let norm = entry.path.replace('\\', "/");
    if norm.starts_with("mods/cobblemmo-ruleta-client") {
        return Some("cobblemmo-ruleta-client".to_string());
    }
    if norm.starts_with("mods/cobblemmo-client") {
        return Some("cobblemmo-client".to_string());
    }
    None
}

/// Merges the base modpack manifest with the live auto-updated `client_mods.json`
/// (and optional `extra-{mode}.json`). Entries in `client_mods.json` always win
/// for matching slot IDs.
pub async fn fetch_merged_manifest(
    client: &Client,
    mode_key: &str,
    manifest_repo_path: &str,
) -> Result<(ModpackManifest, Vec<ManifestFile>), String> {
    let mut base: ModpackManifest = fetch_github_json(client, manifest_repo_path).await?;
    let client_mods_manifest: Option<ClientModsManifest> =
        fetch_github_json(client, "manifests/client_mods.json")
            .await
            .ok();
    let extra_manifest: Option<ClientModsManifest> =
        fetch_github_json(client, &format!("manifests/extra-{}.json", mode_key))
            .await
            .ok();

    let mut overrides_by_slot: HashMap<String, ManifestFile> = HashMap::new();
    let mut tracked_clients: Vec<ManifestFile> = Vec::new();

    if let Some(cm) = client_mods_manifest {
        for mut m in cm.mods {
            // Security guard: NEVER download server-side jars into the player's client!
            let lower = m.path.to_lowercase();
            if lower.contains("-server") || lower.contains("ruleta-server") {
                continue;
            }
            if m.source.is_none() {
                m.source = Some("client".to_string());
            }
            if let Some(slot) = inferred_slot_id(&m) {
                overrides_by_slot.insert(slot, m.clone());
            }
            tracked_clients.push(m);
        }
    }

    // Apply client overrides onto base file list
    let mut merged: Vec<ManifestFile> = Vec::new();
    let mut seen_slots: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for entry in base.files.drain(..) {
        if let Some(slot) = inferred_slot_id(&entry) {
            if let Some(override_entry) = overrides_by_slot.get(&slot) {
                if seen_slots.insert(slot) {
                    seen_paths.insert(override_entry.path.clone());
                    merged.push(override_entry.clone());
                }
                continue;
            } else {
                seen_slots.insert(slot);
                seen_paths.insert(entry.path.clone());
                tracked_clients.push(entry.clone());
                merged.push(entry);
                continue;
            }
        }
        seen_paths.insert(entry.path.clone());
        merged.push(entry);
    }

    // Add any new client mods not present in base
    for (slot, entry) in overrides_by_slot {
        if seen_slots.insert(slot) && seen_paths.insert(entry.path.clone()) {
            merged.push(entry);
        }
    }

    // Add optional team extras
    if let Some(ex) = extra_manifest {
        for entry in ex.mods {
            let lower = entry.path.to_lowercase();
            if lower.contains("-server") || lower.contains("ruleta-server") {
                continue;
            }
            if seen_paths.insert(entry.path.clone()) {
                merged.push(entry);
            }
        }
    }

    base.files = merged;
    Ok((base, tracked_clients))
}

pub fn compute_pending_files(
    manifest: &ModpackManifest,
    game_dir: &Path,
    force_configs: bool,
    force_verify_all: bool,
) -> Vec<ManifestFile> {
    let mut pending = Vec::new();
    for entry in &manifest.files {
        let Some(rel) = safe_rel_path(&entry.path) else {
            continue;
        };
        let target = game_dir.join(&rel);
        if !target.exists() {
            pending.push(entry.clone());
            continue;
        }
        if is_user_config(&entry.path) && !force_configs {
            continue;
        }
        // Fast check: if size differs, immediately mark pending.
        if !force_verify_all && entry.size > 0 {
            if let Ok(meta) = target.metadata() {
                if meta.len() != entry.size {
                    pending.push(entry.clone());
                    continue;
                }
            }
        }
        if !entry.sha256.is_empty() {
            match sha256_file(&target) {
                Ok(local_hash) if local_hash.eq_ignore_ascii_case(&entry.sha256) => {}
                _ => pending.push(entry.clone()),
            }
        }
    }
    pending
}

pub fn build_client_statuses(
    tracked: &[ManifestFile],
    game_dir: &Path,
) -> Vec<ClientModStatus> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in tracked {
        let id = inferred_slot_id(m).unwrap_or_else(|| m.path.clone());
        if !seen.insert(id.clone()) {
            continue;
        }
        let filename = Path::new(&m.path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&m.path)
            .to_string();
        let target = safe_rel_path(&m.path).map(|r| game_dir.join(r));
        let (installed, up_to_date) = match target {
            Some(p) if p.exists() => {
                if m.sha256.is_empty() {
                    (true, true)
                } else {
                    let ok = sha256_file(&p)
                        .map(|h| h.eq_ignore_ascii_case(&m.sha256))
                        .unwrap_or(false);
                    (true, ok)
                }
            }
            _ => (false, false),
        };
        out.push(ClientModStatus {
            id,
            filename,
            version: m.version.clone().unwrap_or_else(|| "1.0.0".to_string()),
            updated_at: m.updated_at.clone().unwrap_or_default(),
            size: m.size,
            installed,
            up_to_date,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Removes files that were previously managed by the launcher but are no longer
/// present in the manifest (for example, an older `cobblemmo-client-1.0.0.jar` after
/// updating to `1.0.1`, or a removed mod). User-added mods are never touched.
pub fn apply_removals(manifest: &ModpackManifest, game_dir: &Path) -> Vec<String> {
    let managed_path = game_dir.join(MANAGED_FILE);
    let current: HashSet<String> = manifest.files.iter().map(|f| f.path.clone()).collect();
    let old: HashSet<String> = std::fs::read_to_string(&managed_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default();

    let mut removed = Vec::new();
    for path_str in old.difference(&current) {
        if let Some(rel) = safe_rel_path(path_str) {
            let full = game_dir.join(rel);
            if full.is_file() && std::fs::remove_file(&full).is_ok() {
                removed.push(path_str.clone());
            }
        }
    }

    // Also remove stale duplicate versions of auto-updated client slots even if
    // the managed file was reset manually.
    let active_client_paths: HashMap<String, String> = manifest
        .files
        .iter()
        .filter_map(|f| inferred_slot_id(f).map(|slot| (slot, f.path.replace('\\', "/"))))
        .collect();
    let mods_dir = game_dir.join("mods");
    if let Ok(entries) = std::fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let rel = format!("mods/{}", name);
            for (slot, active_rel) in &active_client_paths {
                let matches_slot = (slot == "cobblemmo-client"
                    && name.starts_with("cobblemmo-client-")
                    && name.ends_with(".jar"))
                    || (slot == "cobblemmo-ruleta-client"
                        && name.starts_with("cobblemmo-ruleta-client-")
                        && name.ends_with(".jar"));
                if matches_slot && &rel != active_rel {
                    if std::fs::remove_file(entry.path()).is_ok() {
                        removed.push(rel.clone());
                    }
                }
            }
        }
    }

    let mut sorted: Vec<String> = current.into_iter().collect();
    sorted.sort();
    if let Ok(json) = serde_json::to_string_pretty(&sorted) {
        let _ = std::fs::write(managed_path, json);
    }
    removed
}
