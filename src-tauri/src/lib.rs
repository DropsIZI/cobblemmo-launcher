mod auth;
mod commands;
mod config;
mod downloader;
mod manifest;
mod minecraft;
mod skin;

use commands::AppState;
use config::logs_dir;

fn init_logging() {
    let dir = logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file_appender = tracing_appender::rolling::daily(dir, "launcher.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    // Keep guard alive for process lifetime
    Box::leak(Box::new(guard));
    let _ = tracing_subscriber::fmt()
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();
    let state = AppState::new().expect("No se pudo inicializar el estado del launcher");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::start_background_tasks,
            commands::check_updates,
            commands::login_offline,
            commands::login_premium,
            commands::logout,
            commands::get_skin,
            commands::upload_skin,
            commands::reset_skin,
            commands::upload_cape,
            commands::reset_cape,
            commands::save_settings,
            commands::select_mode,
            commands::browse_java,
            commands::open_folder,
            commands::open_external_url,
            commands::repair_configs,
            commands::update_modpack,
            commands::play,
            commands::cancel_play,
        ])
        .run(tauri::generate_context!())
        .expect("Error ejecutando CobbleMMO Network Launcher");
}
