use crate::auth::{login_microsoft, offline_creds, refresh_microsoft, AuthCreds};
use crate::config::{
    available_modes, effective_ram_gb, fallback_news, log_file, logs_dir, mc_dir, mode_dir,
    ms_client_id, recommended_max_ram_gb, recommended_ram_gb, system_ram_gb, LauncherConfig,
    ModeInfo, APP_VERSION, DEFAULT_FABRIC_LOADER, DEFAULT_MC_VERSION, DISCORD_URL, STORE_URL,
    WEB_URL,
};
use crate::downloader::{download_batch, make_http_client, DownloadTask};
use crate::manifest::{
    apply_removals, build_client_statuses, compute_pending_files, fetch_github_json,
    fetch_merged_manifest, is_user_config, safe_rel_path, UpdateCheckResult,
};
use crate::minecraft::{build_and_spawn, detect_java, ensure_java21, ensure_minecraft_and_fabric};
use crate::skin::{resolve_skin_payload, SkinPayload};
use reqwest::Client;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::Mutex;

pub struct AppState {
    pub http: Client,
    pub cfg: Mutex<LauncherConfig>,
    pub creds: Mutex<Option<AuthCreds>>,
    pub playing: AtomicBool,
    pub cancel: Arc<AtomicBool>,
    pub mc_child: Mutex<Option<Child>>,
    pub ms_busy: AtomicBool,
}

impl AppState {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            http: make_http_client()?,
            cfg: Mutex::new(LauncherConfig::load()),
            creds: Mutex::new(None),
            playing: AtomicBool::new(false),
            cancel: Arc::new(AtomicBool::new(false)),
            mc_child: Mutex::new(None),
            ms_busy: AtomicBool::new(false),
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapData {
    pub app_version: String,
    pub modes: Vec<ModeInfo>,
    pub current_mode: String,
    pub ram_gb: u32,
    pub ram_auto: bool,
    pub recommended_ram_gb: u32,
    pub max_ram_gb: u32,
    pub system_ram_gb: u32,
    pub java_path: String,
    pub install_dir: String,
    pub log_path: String,
    pub jvm_extra_args: String,
    pub close_on_launch: bool,
    pub server_host: String,
    pub server_port: u16,
    pub ms_enabled: bool,
    pub logged_in: bool,
    pub premium: bool,
    pub username: String,
    pub news: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
struct ProgressEvent {
    pct: f64,
    label: String,
    detail: Option<String>,
    speed_bps: Option<u64>,
}

fn emit_progress(app: &AppHandle, pct: f64, label: impl Into<String>, detail: Option<String>, speed_bps: Option<u64>) {
    let _ = app.emit(
        "launcher://progress",
        ProgressEvent {
            pct: pct.clamp(0.0, 100.0),
            label: label.into(),
            detail,
            speed_bps,
        },
    );
}

fn fmt_bytes(b: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = b as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{} B", b)
    } else {
        format!("{:.1} {}", val, UNITS[idx])
    }
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> Result<BootstrapData, String> {
    let cfg = state.cfg.lock().await.clone();
    let creds = state.creds.lock().await.clone();
    let modes = available_modes();
    let active_mode = modes
        .iter()
        .find(|m| m.key == cfg.mode && m.enabled)
        .map(|m| m.key.clone())
        .unwrap_or_else(|| "legacy".to_string());

    let detected_java = detect_java(&mc_dir(), &cfg.java_path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let (logged_in, premium, username) = match creds {
        Some(c) => (true, c.user_type == "msa", c.username),
        None if cfg.auth_mode == "offline" && !cfg.username.is_empty() => {
            (true, false, cfg.username.clone())
        }
        None => (false, false, String::new()),
    };

    Ok(BootstrapData {
        app_version: APP_VERSION.to_string(),
        modes,
        current_mode: active_mode.clone(),
        ram_gb: effective_ram_gb(&cfg),
        ram_auto: cfg.ram_auto,
        recommended_ram_gb: recommended_ram_gb(),
        max_ram_gb: recommended_max_ram_gb(),
        system_ram_gb: system_ram_gb(),
        java_path: detected_java,
        install_dir: mode_dir(&active_mode).to_string_lossy().to_string(),
        log_path: log_file().to_string_lossy().to_string(),
        jvm_extra_args: cfg.jvm_extra_args,
        close_on_launch: cfg.close_on_launch,
        server_host: cfg.server_host,
        server_port: cfg.server_port,
        ms_enabled: ms_client_id().is_some(),
        logged_in,
        premium,
        username,
        news: fallback_news(),
    })
}

#[tauri::command]
pub async fn start_background_tasks(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let http = state.http.clone();
    let cfg_snap = state.cfg.lock().await.clone();

    // 1. Restore offline creds immediately into memory if saved
    if cfg_snap.auth_mode == "offline" && !cfg_snap.username.is_empty() {
        let mut creds = state.creds.lock().await;
        if creds.is_none() {
            *creds = Some(offline_creds(&cfg_snap.username));
        }
    }

    // 2. Fetch live news from GitHub
    let app_news = app.clone();
    let http_news = http.clone();
    tokio::spawn(async move {
        if let Ok(val) = fetch_github_json::<serde_json::Value>(&http_news, "news.json").await {
            let list = if let Some(arr) = val.as_array() {
                Some(arr.clone())
            } else {
                val.get("news").and_then(|v| v.as_array()).cloned()
            };
            if let Some(news) = list {
                if !news.is_empty() {
                    let _ = app_news.emit("launcher://news", news);
                }
            }
        }
    });

    // 3. Silent Microsoft token refresh if saved
    if !cfg_snap.ms_refresh_token.is_empty() {
        if let Some(client_id) = ms_client_id() {
            let app_auth = app.clone();
            let http_auth = http.clone();
            let refresh_tok = cfg_snap.ms_refresh_token.clone();
            tokio::spawn(async move {
                use tauri::Manager;
                let st = app_auth.state::<AppState>();
                match refresh_microsoft(&http_auth, &client_id, &refresh_tok).await {
                    Ok((creds, new_refresh)) => {
                        let mut cfg = st.cfg.lock().await;
                        cfg.auth_mode = "premium".to_string();
                        cfg.username = creds.username.clone();
                        cfg.ms_refresh_token = new_refresh;
                        let _ = cfg.save();
                        drop(cfg);
                        *st.creds.lock().await = Some(creds.clone());
                        let _ = app_auth.emit(
                            "launcher://login",
                            serde_json::json!({
                                "loggedIn": true,
                                "premium": true,
                                "username": creds.username
                            }),
                        );
                    }
                    Err(_) => {
                        let mut cfg = st.cfg.lock().await;
                        cfg.ms_refresh_token.clear();
                        if cfg.auth_mode == "premium" {
                            cfg.auth_mode = "none".to_string();
                        }
                        let _ = cfg.save();
                    }
                }
            });
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn check_updates(state: State<'_, AppState>, force_verify: Option<bool>) -> Result<UpdateCheckResult, String> {
    let cfg = state.cfg.lock().await.clone();
    let modes = available_modes();
    let mode = modes
        .iter()
        .find(|m| m.key == cfg.mode)
        .unwrap_or(&modes[0]);
    let game_dir = mode_dir(&mode.key);
    let _ = std::fs::create_dir_all(&game_dir);

    match fetch_merged_manifest(&state.http, &mode.key, &mode.manifest_path).await {
        Ok((manifest, tracked_clients)) => {
            if !manifest.server_host.is_empty() {
                let mut c = state.cfg.lock().await;
                c.server_host = manifest.server_host.clone();
                c.server_port = manifest.server_port;
                let _ = c.save();
            }
            let force_cfgs = manifest.config_version > cfg.applied_config_version;
            let pending = compute_pending_files(
                &manifest,
                &game_dir,
                force_cfgs,
                force_verify.unwrap_or(false),
            );
            let pending_bytes: u64 = pending.iter().map(|f| f.size).sum();
            let client_mods = build_client_statuses(&tracked_clients, &game_dir);
            let message = if pending.is_empty() {
                format!("Todo al día · {} archivos verificados", manifest.files.len())
            } else {
                format!(
                    "Actualización disponible · {} archivo(s) ({})",
                    pending.len(),
                    fmt_bytes(pending_bytes)
                )
            };
            Ok(UpdateCheckResult {
                ok: true,
                offline_fallback: false,
                message,
                modpack_version: manifest.version,
                minecraft_version: manifest.minecraft_version,
                fabric_loader: manifest.fabric_loader,
                server_host: manifest.server_host,
                server_port: manifest.server_port,
                total_files: manifest.files.len(),
                pending_count: pending.len(),
                pending_bytes,
                client_mods,
            })
        }
        Err(err) => {
            tracing::warn!("No se pudo comprobar actualizaciones: {}", err);
            Ok(UpdateCheckResult {
                ok: false,
                offline_fallback: true,
                message: "No se pudo comprobar actualizaciones".to_string(),
                modpack_version: "—".to_string(),
                minecraft_version: DEFAULT_MC_VERSION.to_string(),
                fabric_loader: DEFAULT_FABRIC_LOADER.to_string(),
                server_host: cfg.server_host,
                server_port: cfg.server_port,
                total_files: 0,
                pending_count: 0,
                pending_bytes: 0,
                client_mods: Vec::new(),
            })
        }
    }
}

#[tauri::command]
pub async fn login_offline(username: String, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let creds = offline_creds(&username);
    {
        let mut cfg = state.cfg.lock().await;
        cfg.auth_mode = "offline".to_string();
        cfg.username = creds.username.clone();
        let _ = cfg.save();
    }
    *state.creds.lock().await = Some(creds.clone());
    Ok(serde_json::json!({
        "loggedIn": true,
        "premium": false,
        "username": creds.username
    }))
}

#[tauri::command]
pub async fn login_premium(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let client_id = ms_client_id().ok_or_else(|| {
        "Login Microsoft aún no configurado (falta Azure Client ID en el build o en ms_config.json). Puedes entrar en modo Offline.".to_string()
    })?;
    if state.ms_busy.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let http = state.http.clone();
    tokio::spawn(async move {
        use tauri::Manager;
        let st = app.state::<AppState>();
        let app_msg = app.clone();
        let res = login_microsoft(&http, &client_id, move |msg, ok| {
            let _ = app_msg.emit(
                "launcher://ms-status",
                serde_json::json!({ "message": msg, "ok": ok }),
            );
        })
        .await;

        match res {
            Ok((creds, refresh)) => {
                let mut cfg = st.cfg.lock().await;
                cfg.auth_mode = "premium".to_string();
                cfg.username = creds.username.clone();
                cfg.ms_refresh_token = refresh;
                let _ = cfg.save();
                drop(cfg);
                *st.creds.lock().await = Some(creds.clone());
                let _ = app.emit(
                    "launcher://login",
                    serde_json::json!({
                        "loggedIn": true,
                        "premium": true,
                        "username": creds.username
                    }),
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "launcher://ms-status",
                    serde_json::json!({ "message": e, "ok": false }),
                );
            }
        }
        st.ms_busy.store(false, Ordering::SeqCst);
    });
    Ok(())
}

#[tauri::command]
pub async fn logout(state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.cfg.lock().await;
    cfg.auth_mode = "none".to_string();
    cfg.ms_refresh_token.clear();
    let _ = cfg.save();
    drop(cfg);
    *state.creds.lock().await = None;
    Ok(())
}

#[tauri::command]
pub async fn get_skin(state: State<'_, AppState>) -> Result<SkinPayload, String> {
    let cfg = state.cfg.lock().await.clone();
    let creds = state.creds.lock().await.clone();
    let gdir = mode_dir(&cfg.mode);
    let is_premium = creds.as_ref().map(|c| c.user_type == "msa").unwrap_or(false);
    let uid = creds.as_ref().map(|c| c.uuid.as_str());
    Ok(resolve_skin_payload(&state.http, &gdir, uid, is_premium).await)
}

#[tauri::command]
pub async fn upload_skin(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let file = app
        .dialog()
        .file()
        .add_filter("Skin PNG", &["png"])
        .blocking_pick_file();
    let Some(picked) = file else {
        return Ok("Subida cancelada.".to_string());
    };
    let src = picked.into_path().map_err(|e| e.to_string())?;
    let cfg = state.cfg.lock().await.clone();
    let dest_dir = mode_dir(&cfg.mode);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    std::fs::copy(&src, dest_dir.join("skin.png")).map_err(|e| e.to_string())?;
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("skin.png")
        .to_string();
    Ok(format!("Skin aplicada: {}", name))
}

#[tauri::command]
pub async fn reset_skin(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.cfg.lock().await.clone();
    let p = mode_dir(&cfg.mode).join("skin.png");
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    }
    Ok("Skin restablecida.".to_string())
}

#[tauri::command]
pub async fn upload_cape(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let file = app
        .dialog()
        .file()
        .add_filter("Capa PNG", &["png"])
        .blocking_pick_file();
    let Some(picked) = file else {
        return Ok("Subida cancelada.".to_string());
    };
    let src = picked.into_path().map_err(|e| e.to_string())?;
    let cfg = state.cfg.lock().await.clone();
    let dest_dir = mode_dir(&cfg.mode);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    std::fs::copy(&src, dest_dir.join("cape.png")).map_err(|e| e.to_string())?;
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("cape.png")
        .to_string();
    Ok(format!("Capa aplicada: {}", name))
}

#[tauri::command]
pub async fn reset_cape(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.cfg.lock().await.clone();
    let p = mode_dir(&cfg.mode).join("cape.png");
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    }
    Ok("Capa restablecida.".to_string())
}

#[tauri::command]
pub async fn save_settings(
    ram_gb: u32,
    java_path: String,
    jvm_extra_args: String,
    close_on_launch: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.cfg.lock().await;
    cfg.ram_gb = ram_gb.clamp(2, recommended_max_ram_gb());
    cfg.ram_auto = false;
    cfg.java_path = java_path.trim().to_string();
    cfg.jvm_extra_args = jvm_extra_args.trim().to_string();
    cfg.close_on_launch = close_on_launch;
    cfg.save()
}

#[tauri::command]
pub async fn select_mode(mode_key: String, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let modes = available_modes();
    let Some(m) = modes.iter().find(|x| x.key == mode_key && x.enabled) else {
        return Err("Ese modo aún no está disponible.".to_string());
    };
    let mut cfg = state.cfg.lock().await;
    cfg.mode = m.key.clone();
    cfg.save()?;
    Ok(serde_json::json!({
        "mode": m.key,
        "installDir": mode_dir(&m.key).to_string_lossy().to_string(),
        "ram": cfg.ram_gb
    }))
}

#[tauri::command]
pub async fn browse_java(app: AppHandle) -> Result<String, String> {
    let mut dialog = app.dialog().file();
    if cfg!(target_os = "windows") {
        dialog = dialog.add_filter("Java ejecutable", &["exe"]);
    }
    let picked = dialog.blocking_pick_file();
    match picked {
        Some(f) => Ok(f.into_path().map_err(|e| e.to_string())?.to_string_lossy().to_string()),
        None => Ok(String::new()),
    }
}

#[tauri::command]
pub async fn open_folder(kind: String, state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.cfg.lock().await.clone();
    let base = mode_dir(&cfg.mode);
    let path: PathBuf = match kind.as_str() {
        "install" => base,
        "mods" => base.join("mods"),
        "shaders" => base.join("shaderpacks"),
        "resourcepacks" => base.join("resourcepacks"),
        "logs" => logs_dir(),
        _ => base,
    };
    let _ = std::fs::create_dir_all(&path);
    open::that(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn open_external_url(kind: String) -> Result<(), String> {
    let url = match kind.as_str() {
        "discord" => DISCORD_URL,
        "store" => STORE_URL,
        "web" => WEB_URL,
        _ => return Err("Enlace no reconocido.".to_string()),
    };
    open::that(url).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn repair_configs(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.playing.load(Ordering::SeqCst) {
        return Err("No puedes restaurar configs mientras Minecraft está ejecutándose.".to_string());
    }
    let cfg = state.cfg.lock().await.clone();
    let modes = available_modes();
    let mode = modes
        .iter()
        .find(|m| m.key == cfg.mode)
        .unwrap_or(&modes[0]);
    let game_dir = mode_dir(&mode.key);

    emit_progress(&app, 5.0, "Descargando configs del servidor…", None, None);
    let (manifest, _) = fetch_merged_manifest(&state.http, &mode.key, &mode.manifest_path).await?;
    let tasks: Vec<DownloadTask> = manifest
        .files
        .into_iter()
        .filter(|f| is_user_config(&f.path))
        .filter_map(|f| {
            safe_rel_path(&f.path).map(|rel| DownloadTask {
                label: f.path.clone(),
                url: f.url,
                dest: game_dir.join(rel),
                size: f.size,
                sha256: if f.sha256.is_empty() { None } else { Some(f.sha256) },
                sha1: None,
            })
        })
        .collect();

    if tasks.is_empty() {
        emit_progress(&app, 100.0, "No hay archivos de config en el manifest.", None, None);
        return Ok(());
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let app_p = app.clone();
    let errs = download_batch(&state.http, tasks, 8, cancel, move |p| {
        let pct = 5.0 + (p.done_files as f64 / p.total_files.max(1) as f64) * 95.0;
        emit_progress(
            &app_p,
            pct,
            format!("Restaurando configs ({}/{})", p.done_files, p.total_files),
            Some(p.current_file),
            Some(p.speed_bps),
        );
    })
    .await;

    if !errs.is_empty() {
        return Err(format!("No se pudieron restaurar {} archivo(s).", errs.len()));
    }
    emit_progress(&app, 100.0, "Configuración restaurada.", None, None);
    Ok(())
}

#[tauri::command]
pub async fn update_modpack(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.playing.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    state.cancel.store(false, Ordering::SeqCst);

    let cfg = state.cfg.lock().await.clone();
    let http = state.http.clone();
    let cancel = state.cancel.clone();

    tokio::spawn(async move {
        use tauri::Manager;
        let st = app.state::<AppState>();
        let _ = app.emit("launcher://updating", true);

        let result: Result<usize, String> = async {
            let modes = available_modes();
            let mode = modes
                .iter()
                .find(|m| m.key == cfg.mode)
                .unwrap_or(&modes[0]);
            let game_dir = mode_dir(&mode.key);
            std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;

            emit_progress(&app, 4.0, "Buscando actualizaciones…", None, None);
            let (manifest, tracked_clients) =
                fetch_merged_manifest(&http, &mode.key, &mode.manifest_path).await?;
            let force_cfgs = manifest.config_version > cfg.applied_config_version;
            let pending = compute_pending_files(&manifest, &game_dir, force_cfgs, false);
            let total_files = manifest.files.len();

            if !pending.is_empty() {
                let total_bytes: u64 = pending.iter().map(|f| f.size).sum();
                emit_progress(
                    &app,
                    8.0,
                    format!(
                        "Actualizando {} archivo(s) ({})",
                        pending.len(),
                        fmt_bytes(total_bytes)
                    ),
                    None,
                    None,
                );
                let tasks: Vec<DownloadTask> = pending
                    .iter()
                    .filter_map(|f| {
                        safe_rel_path(&f.path).map(|rel| DownloadTask {
                            label: f.path.clone(),
                            url: f.url.clone(),
                            dest: game_dir.join(rel),
                            size: f.size,
                            sha256: if f.sha256.is_empty() {
                                None
                            } else {
                                Some(f.sha256.clone())
                            },
                            sha1: None,
                        })
                    })
                    .collect();

                let app_dl = app.clone();
                let errs = download_batch(&http, tasks, 8, cancel.clone(), move |p| {
                    let frac = if p.total_bytes > 0 {
                        p.done_bytes as f64 / p.total_bytes as f64
                    } else {
                        p.done_files as f64 / p.total_files.max(1) as f64
                    };
                    let pct = 8.0 + frac * 88.0;
                    emit_progress(
                        &app_dl,
                        pct,
                        format!(
                            "Actualizando ({}/{}) · {}/{}",
                            p.done_files,
                            p.total_files,
                            fmt_bytes(p.done_bytes),
                            fmt_bytes(p.total_bytes)
                        ),
                        None,
                        Some(p.speed_bps),
                    );
                })
                .await;

                if cancel.load(Ordering::Relaxed) {
                    return Err("Actualización cancelada.".to_string());
                }
                if !errs.is_empty() {
                    return Err(format!(
                        "No se pudieron actualizar {} archivo(s). Reintenta.",
                        errs.len()
                    ));
                }
            }

            let removed = apply_removals(&manifest, &game_dir);
            if !removed.is_empty() {
                tracing::info!("Archivos antiguos eliminados: {:?}", removed);
            }
            if force_cfgs {
                let mut c = st.cfg.lock().await;
                c.applied_config_version = manifest.config_version;
                let _ = c.save();
            }
            let statuses = build_client_statuses(&tracked_clients, &game_dir);
            let _ = app.emit("launcher://clients-updated", statuses);
            emit_progress(&app, 100.0, "Actualizado · Listo para jugar", None, None);
            Ok(total_files)
        }
        .await;

        match result {
            Ok(total) => {
                let _ = app.emit(
                    "launcher://update-complete",
                    serde_json::json!({ "ok": true, "totalFiles": total }),
                );
            }
            Err(err) => {
                tracing::error!("Error actualizando: {}", err);
                emit_progress(&app, 0.0, err, None, None);
                let _ = app.emit(
                    "launcher://update-complete",
                    serde_json::json!({ "ok": false }),
                );
            }
        }
        st.playing.store(false, Ordering::SeqCst);
        let _ = app.emit("launcher://updating", false);
    });

    Ok(())
}

#[tauri::command]
pub async fn play(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.playing.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    state.cancel.store(false, Ordering::SeqCst);

    let cfg = state.cfg.lock().await.clone();
    let creds = {
        let guard = state.creds.lock().await.clone();
        match guard {
            Some(c) => c,
            None if cfg.auth_mode == "offline" && !cfg.username.is_empty() => {
                offline_creds(&cfg.username)
            }
            None => {
                state.playing.store(false, Ordering::SeqCst);
                let _ = app.emit("launcher://require-login", true);
                return Err("Inicia sesión para jugar.".to_string());
            }
        }
    };

    let http = state.http.clone();
    let cancel = state.cancel.clone();

    tokio::spawn(async move {
        use tauri::Manager;
        let st = app.state::<AppState>();
        let _ = app.emit("launcher://playing", true);

        let result: Result<(), String> = async {
            let modes = available_modes();
            let mode = modes
                .iter()
                .find(|m| m.key == cfg.mode)
                .unwrap_or(&modes[0]);
            let game_dir = mode_dir(&mode.key);
            let mc_root = mc_dir();
            std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&mc_root).map_err(|e| e.to_string())?;

            // 1. Fetch manifest + live client_mods.json
            emit_progress(&app, 2.0, "Comprobando actualizaciones del servidor…", None, None);
            let (manifest, tracked_clients) =
                fetch_merged_manifest(&http, &mode.key, &mode.manifest_path).await?;
            let force_cfgs = manifest.config_version > cfg.applied_config_version;
            let pending = compute_pending_files(&manifest, &game_dir, force_cfgs, false);

            if !pending.is_empty() {
                let total_bytes: u64 = pending.iter().map(|f| f.size).sum();
                tracing::info!("Descargando {} archivos ({})", pending.len(), fmt_bytes(total_bytes));
                emit_progress(
                    &app,
                    5.0,
                    format!("Descargando {} archivo(s) ({})", pending.len(), fmt_bytes(total_bytes)),
                    None,
                    None,
                );
                let tasks: Vec<DownloadTask> = pending
                    .iter()
                    .filter_map(|f| {
                        safe_rel_path(&f.path).map(|rel| DownloadTask {
                            label: f.path.clone(),
                            url: f.url.clone(),
                            dest: game_dir.join(rel),
                            size: f.size,
                            sha256: if f.sha256.is_empty() {
                                None
                            } else {
                                Some(f.sha256.clone())
                            },
                            sha1: None,
                        })
                    })
                    .collect();

                let app_dl = app.clone();
                let errs = download_batch(&http, tasks, 8, cancel.clone(), move |p| {
                    let frac = if p.total_bytes > 0 {
                        p.done_bytes as f64 / p.total_bytes as f64
                    } else {
                        p.done_files as f64 / p.total_files.max(1) as f64
                    };
                    let pct = 5.0 + frac * 32.0;
                    emit_progress(
                        &app_dl,
                        pct,
                        format!(
                            "Descargando mods ({}/{}) · {}/{}",
                            p.done_files,
                            p.total_files,
                            fmt_bytes(p.done_bytes),
                            fmt_bytes(p.total_bytes)
                        ),
                        Some(p.current_file),
                        Some(p.speed_bps),
                    );
                })
                .await;

                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelado.".to_string());
                }
                if !errs.is_empty() {
                    let first = errs
                        .first()
                        .map(|(f, e)| format!("{}: {}", f, e))
                        .unwrap_or_default();
                    return Err(format!(
                        "No se pudieron descargar {} archivo(s) ({}).",
                        errs.len(),
                        first
                    ));
                }
            }

            // 2. Clean up removed / superseded jars (including old cobblemmo-client versions)
            let removed = apply_removals(&manifest, &game_dir);
            if !removed.is_empty() {
                tracing::info!("Archivos antiguos eliminados: {:?}", removed);
            }
            if force_cfgs {
                let mut c = st.cfg.lock().await;
                c.applied_config_version = manifest.config_version;
                let _ = c.save();
            }

            // Notify UI of fresh client mod statuses
            let statuses = build_client_statuses(&tracked_clients, &game_dir);
            let _ = app.emit("launcher://clients-updated", statuses);

            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelado.".to_string());
            }

            // 3. Ensure Minecraft + Fabric Loader
            let mc_ver = if manifest.minecraft_version.is_empty() {
                DEFAULT_MC_VERSION.to_string()
            } else {
                manifest.minecraft_version.clone()
            };
            let loader_ver = if manifest.fabric_loader.is_empty() {
                DEFAULT_FABRIC_LOADER.to_string()
            } else {
                manifest.fabric_loader.clone()
            };

            let app_mc = app.clone();
            let fab_id = ensure_minecraft_and_fabric(
                &http,
                &mc_root,
                &mc_ver,
                &loader_ver,
                cancel.clone(),
                move |pct, msg| emit_progress(&app_mc, pct, msg, None, None),
            )
            .await?;

            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelado.".to_string());
            }

            // 4. Ensure Java 21
            let app_j = app.clone();
            let java_path = ensure_java21(
                &http,
                &mc_root,
                &cfg.java_path,
                cancel.clone(),
                move |pct, msg| emit_progress(&app_j, pct, msg, None, None),
            )
            .await?;

            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelado.".to_string());
            }

            // 5. Launch!
            emit_progress(&app, 98.0, "Iniciando Minecraft…", None, None);
            let server_host = if !manifest.server_host.is_empty() {
                manifest.server_host.as_str()
            } else {
                cfg.server_host.as_str()
            };
            let server_port = if manifest.server_port > 0 {
                manifest.server_port
            } else {
                cfg.server_port
            };
            let launch_ram = effective_ram_gb(&cfg);
            let child = build_and_spawn(
                &mc_root,
                &game_dir,
                &mc_ver,
                &fab_id,
                &java_path,
                launch_ram,
                &cfg.jvm_extra_args,
                &creds,
                server_host,
                server_port,
            )?;

            *st.mc_child.lock().await = Some(child);
            emit_progress(
                &app,
                100.0,
                "Minecraft está ejecutándose…",
                Some(format!("{} · Fabric {} · {} GB RAM", mc_ver, loader_ver, launch_ram)),
                None,
            );

            if cfg.close_on_launch {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let _ = app.exit(0);
            }

            // Poll until Minecraft closes
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(750)).await;
                let mut guard = st.mc_child.lock().await;
                let finished = match guard.as_mut() {
                    Some(c) => match c.try_wait() {
                        Ok(Some(_)) => true,
                        Ok(None) => false,
                        Err(_) => true,
                    },
                    None => true,
                };
                if finished {
                    *guard = None;
                    break;
                }
            }

            if !cancel.load(Ordering::Relaxed) {
                emit_progress(&app, 100.0, "Minecraft cerrado. Listo para volver a jugar.", None, None);
            }
            Ok(())
        }
        .await;

        if let Err(err) = result {
            tracing::error!("Fallo al iniciar: {}", err);
            emit_progress(&app, 0.0, err, None, None);
        }
        st.playing.store(false, Ordering::SeqCst);
        let _ = app.emit("launcher://playing", false);
    });

    Ok(())
}

#[tauri::command]
pub async fn cancel_play(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.cancel.store(true, Ordering::SeqCst);
    if let Some(mut child) = state.mc_child.lock().await.take() {
        let _ = child.kill();
    }
    state.playing.store(false, Ordering::SeqCst);
    let _ = app.emit("launcher://playing", false);
    emit_progress(&app, 0.0, "Cancelado.", None, None);
    Ok(())
}
