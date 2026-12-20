use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use sysinfo::System;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_MC_VERSION: &str = "1.21.1";
pub const DEFAULT_FABRIC_LOADER: &str = "0.20.1";

pub const GITHUB_OWNER: &str = "DropsIZI";
pub const MODPACK_REPO: &str = "cobblemmo-modpack";

pub const DISCORD_URL: &str = "https://discord.gg/PDzhV7CnhG";
pub const STORE_URL: &str = "https://tienda-cobblemmo.pages.dev";
pub const WEB_URL: &str = "https://tienda-cobblemmo.pages.dev";

pub const MANAGED_FILE: &str = ".cobblemmo_managed.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeInfo {
    pub key: String,
    pub label: String,
    pub subtitle: String,
    pub recommended_ram_gb: u32,
    pub manifest_path: String,
    pub enabled: bool,
}

pub fn available_modes() -> Vec<ModeInfo> {
    vec![ModeInfo {
        key: "legacy".to_string(),
        label: "CobbleMMO Network".to_string(),
        subtitle: "Fabric 1.21.1 · Cliente oficial".to_string(),
        recommended_ram_gb: 6,
        manifest_path: "manifests/legacy.json".to_string(),
        enabled: true,
    }]
}

pub fn base_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        base.data_dir().join("CobbleMMO")
    } else {
        PathBuf::from(".").join("CobbleMMO")
    }
}

pub fn mc_dir() -> PathBuf {
    base_dir().join(".minecraft")
}

pub fn logs_dir() -> PathBuf {
    base_dir().join("logs")
}

pub fn log_file() -> PathBuf {
    logs_dir().join("launcher.log")
}

pub fn config_file() -> PathBuf {
    base_dir().join("launcher.json")
}

pub fn mode_dir(mode_key: &str) -> PathBuf {
    base_dir().join("instances").join(mode_key)
}

pub fn system_ram_gb() -> u32 {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_bytes = sys.total_memory();
    let gb = (total_bytes / (1024 * 1024 * 1024)) as u32;
    gb.clamp(4, 128)
}

pub fn recommended_max_ram_gb() -> u32 {
    let total = system_ram_gb();
    total.saturating_sub(2).clamp(4, 32)
}

pub fn recommended_ram_gb_for(total_gb: u32) -> u32 {
    if total_gb <= 6 {
        3
    } else if total_gb <= 8 {
        4
    } else if total_gb <= 16 {
        6
    } else {
        8
    }
}

pub fn recommended_ram_gb() -> u32 {
    recommended_ram_gb_for(system_ram_gb())
}

pub fn effective_ram_gb(cfg: &LauncherConfig) -> u32 {
    let max_ram = recommended_max_ram_gb();
    let chosen = if cfg.ram_auto {
        recommended_ram_gb()
    } else {
        cfg.ram_gb
    };
    chosen.clamp(2, max_ram)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub mode: String,
    pub ram_gb: u32,
    pub ram_auto: bool,
    pub applied_config_version: u32,
    pub java_path: String,
    pub auth_mode: String, // "none" | "offline" | "premium"
    pub username: String,
    pub ms_refresh_token: String,
    pub jvm_extra_args: String,
    pub close_on_launch: bool,
    pub server_host: String,
    pub server_port: u16,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            mode: "legacy".to_string(),
            ram_gb: recommended_ram_gb(),
            ram_auto: true,
            applied_config_version: 0,
            java_path: String::new(),
            auth_mode: "none".to_string(),
            username: String::new(),
            ms_refresh_token: String::new(),
            jvm_extra_args: String::new(),
            close_on_launch: false,
            server_host: String::new(),
            server_port: 25565,
        }
    }
}

impl LauncherConfig {
    pub fn load() -> Self {
        let _ = std::fs::create_dir_all(base_dir());
        let path = config_file();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<LauncherConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(base_dir()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(config_file(), json).map_err(|e| e.to_string())
    }
}

/// Optional Azure Application (Client) ID for Microsoft OAuth 2.0 + PKCE.
/// Priority: compile-time env COBBLEMMO_MS_CLIENT_ID -> runtime %APPDATA%/CobbleMMO/ms_config.json.
pub fn ms_client_id() -> Option<String> {
    if let Some(id) = option_env!("COBBLEMMO_MS_CLIENT_ID") {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let runtime_cfg = base_dir().join("ms_config.json");
    if let Ok(raw) = std::fs::read_to_string(runtime_cfg) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(id) = v.get("client_id").and_then(|x| x.as_str()) {
                let trimmed = id.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

pub fn github_raw_url(repo_path: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{}/{}/main/{}",
        GITHUB_OWNER, MODPACK_REPO, repo_path
    )
}

pub fn github_api_raw_url(repo_path: &str) -> String {
    format!(
        "https://api.github.com/repos/{}/{}/contents/{}",
        GITHUB_OWNER, MODPACK_REPO, repo_path
    )
}

pub fn fallback_news() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "tag": "LANZAMIENTO",
            "date": "2026",
            "title": "Bienvenido a CobbleMMO Network",
            "text": "Nuevo launcher nativo en Rust: más rápido, más ligero y con actualización automática de clientes.",
            "body": [
                "El nuevo launcher oficial de CobbleMMO Network está construido en Rust + Tauri 2 para arrancar en menos de un segundo y descargar todos los mods en paralelo.",
                "Cada vez que se compila una nueva versión de cobblemmo-client o cobblemmo-ruleta-client, el launcher la detecta y descarga automáticamente sin que tengas que tocar nada.",
                "Entra al Discord oficial para ver novedades, eventos, torneos y la fecha de apertura de la IP."
            ]
        }),
        serde_json::json!({
            "tag": "MODOS",
            "date": "LEGACY & GLITCH",
            "title": "Dos mundos, una sola red",
            "text": "Explora regiones y clasificatorias en Legacy, o prepárate para el desafío hardcore en Glitch.",
            "body": [
                "Legacy es el modo principal de la red: regiones que se desbloquean al vencer al campeón, PokePad integrado, ruleta de eventos y clasificatorias por temporada.",
                "Glitch llegará próximamente como un servidor hardcore con recompensas exclusivas conectadas a Legacy."
            ]
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_ram_bounds_are_valid() {
        let modes = available_modes();
        assert_eq!(modes.len(), 1);
        assert!(modes[0].key == "legacy" && modes[0].enabled);
        let sys_ram = system_ram_gb();
        let max_ram = recommended_max_ram_gb();
        assert!(sys_ram >= 4);
        assert!((4..=32).contains(&max_ram));
        assert_eq!(recommended_ram_gb_for(4), 3);
        assert_eq!(recommended_ram_gb_for(6), 3);
        assert_eq!(recommended_ram_gb_for(8), 4);
        assert_eq!(recommended_ram_gb_for(12), 6);
        assert_eq!(recommended_ram_gb_for(16), 6);
        assert_eq!(recommended_ram_gb_for(24), 8);
        assert_eq!(recommended_ram_gb_for(32), 8);
    }
}
