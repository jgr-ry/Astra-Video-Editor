//! Aplicación de escritorio: conecta `astra-core` con la ventana mediante Tauri.

mod commands;
mod quiet;
mod release;
mod sink;
mod updates;

use astra_core::{AppPaths, Editor};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, WindowEvent};

pub struct AppState {
    pub editor: Editor,
    /// Se activa cuando el usuario ya ha confirmado el cierre.
    pub allow_close: AtomicBool,
    pub startup_file: Mutex<Option<PathBuf>>,
}

/// Primer argumento de la línea de órdenes que sea un proyecto `.astra`.
fn startup_project_from_args() -> Option<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("astra")) && p.is_file())
}

fn ffmpeg_search_dirs(app: &tauri::App) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // FFmpeg incluido en el instalador (ver scripts/fetch-ffmpeg.ps1).
    if let Ok(res) = app.path().resource_dir() {
        dirs.push(res.join("ffmpeg"));
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)) {
        dirs.push(exe_dir.join("ffmpeg"));
        dirs.push(exe_dir);
    }
    // Durante el desarrollo: la carpeta de binarios del repositorio.
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries").join("ffmpeg"));
    }
    dirs
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(5 * 1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: None }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let path = app.path();
            let paths = AppPaths {
                config_dir: path.app_config_dir()?,
                data_dir: path.app_local_data_dir()?,
                cache_dir: path.app_cache_dir()?.join("media-cache"),
                ffmpeg_search_dirs: ffmpeg_search_dirs(app),
            };
            log::info!("Astra {} · datos en {}", astra_core::APP_VERSION, paths.data_dir.display());

            // La vista previa puede leer la caché (miniaturas, proxies) completa.
            std::fs::create_dir_all(&paths.cache_dir)?;
            app.asset_protocol_scope().allow_directory(&paths.cache_dir, true)?;

            // Tras una actualización se vuelve a abrir el proyecto que había.
            let reopen = updates::arrived(&paths.data_dir);

            let sink = Arc::new(sink::TauriSink::new(app.handle().clone()));
            let editor = Editor::new(paths, sink);
            app.manage(AppState {
                editor,
                allow_close: AtomicBool::new(false),
                startup_file: Mutex::new(startup_project_from_args().or(reopen)),
            });
            updates::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.allow_close.load(Ordering::SeqCst) {
                    return;
                }
                let dirty = state.editor.snapshot().map(|s| s.dirty).unwrap_or(false);
                if dirty || state.editor.job_manager().is_exporting() {
                    // La interfaz pregunta si guardar, descartar o cancelar (y si se corta la exportación).
                    api.prevent_close();
                    let _ = window.emit(sink::EVENT_CLOSE_REQUESTED, ());
                } else {
                    let _ = state.editor.close_project(false);
                    state.editor.shutdown();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::take_startup_file,
            commands::get_settings,
            commands::update_settings,
            commands::list_templates,
            commands::recent_projects,
            commands::remove_recent,
            commands::cache_info,
            commands::clear_cache,
            commands::quit_app,
            commands::project_snapshot,
            commands::new_project,
            commands::open_project,
            commands::save_project,
            commands::save_project_as,
            commands::duplicate_project,
            commands::close_project,
            commands::rename_project,
            commands::update_project_settings,
            commands::undo,
            commands::redo,
            commands::list_recoveries,
            commands::recover_project,
            commands::discard_recovery,
            commands::import_media,
            commands::list_jobs,
            commands::cancel_job,
            commands::rename_media,
            commands::set_favorite,
            commands::move_media,
            commands::remove_media,
            commands::generate_proxy,
            commands::media_waveform,
            commands::relink_media,
            commands::search_missing,
            commands::collect_media,
            commands::timeline_edit,
            commands::export_options,
            commands::text_preview,
            commands::import_subtitles,
            commands::export_subtitles,
            commands::normalize_audio,
            commands::remove_silences,
            commands::duck_under_voice,
            commands::mark_beats,
            commands::process_clip,
            commands::import_lut,
            commands::lut_table,
            commands::remove_lut,
            commands::relink_lut,
            commands::split_scenes,
            commands::capture_frame,
            commands::export_check,
            commands::start_export,
            commands::create_bin,
            commands::rename_bin,
            commands::move_bin,
            commands::delete_bin,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::add_to_collection,
            commands::remove_from_collection,
            updates::update_info,
            updates::update_check,
            updates::update_install,
            updates::update_hold,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Astra Video Editor");
}
