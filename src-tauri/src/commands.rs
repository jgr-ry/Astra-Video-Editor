//! Comandos que la interfaz invoca. Son envoltorios finos sobre `astra_core::Editor`:
//! la lógica vive en el núcleo, donde está probada.

use crate::AppState;
use astra_core::editor::{CacheInfo, Capabilities, ExportStarted, OpenReport, SubtitleExport, TextPreview, TimelineEditResult};
use astra_core::timeline::style::TextSpec;
use astra_core::render::presets::ExportOption;
use astra_core::render::{ExportCheck, ExportSettings};
use astra_core::timeline::ops::TimelineOp;
use astra_core::jobs::{JobId, JobInfo};
use astra_core::project::templates::ProjectTemplate;
use astra_core::project::ProjectSettings;
use astra_core::recent::RecentProject;
use astra_core::recovery::RecoveryInfo;
use astra_core::session::ProjectSnapshot;
use astra_core::settings::AppSettings;
use astra_core::{AstraError, ErrorPayload};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

type CmdResult<T> = Result<T, ErrorPayload>;

fn err(e: AstraError) -> ErrorPayload {
    e.to_payload()
}

/// Autoriza al protocolo de assets a servir los archivos de los medios del
/// proyecto (y solo esos), para que la vista previa pueda reproducirlos.
fn allow_media(app: &AppHandle, snapshot: &ProjectSnapshot) {
    let scope = app.asset_protocol_scope();
    for m in &snapshot.project.media {
        if let Err(e) = scope.allow_file(&m.path) {
            log::warn!("No se pudo autorizar {}: {e}", m.path.display());
        }
    }
}

fn deliver(app: &AppHandle, snapshot: ProjectSnapshot) -> ProjectSnapshot {
    allow_media(app, &snapshot);
    snapshot
}

fn deliver_report(app: &AppHandle, report: OpenReport) -> OpenReport {
    allow_media(app, &report.snapshot);
    report
}

// --- Aplicación ---------------------------------------------------------------

#[tauri::command]
pub fn app_info(state: State<AppState>) -> Capabilities {
    state.editor.capabilities()
}

/// Proyecto `.astra` recibido al abrir la aplicación (doble clic en el archivo).
#[tauri::command]
pub fn take_startup_file(state: State<AppState>) -> Option<PathBuf> {
    state.startup_file.lock().map(|mut f| f.take()).ok().flatten()
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> AppSettings {
    state.editor.settings()
}

#[tauri::command]
pub fn update_settings(state: State<AppState>, settings: AppSettings) -> CmdResult<AppSettings> {
    state.editor.update_settings(settings).map_err(err)
}

#[tauri::command]
pub fn list_templates(state: State<AppState>) -> Vec<ProjectTemplate> {
    state.editor.templates()
}

#[tauri::command]
pub fn recent_projects(state: State<AppState>) -> Vec<RecentProject> {
    state.editor.recent_projects()
}

#[tauri::command]
pub fn remove_recent(state: State<AppState>, path: PathBuf) -> CmdResult<Vec<RecentProject>> {
    state.editor.remove_recent(&path).map_err(err)
}

#[tauri::command]
pub fn cache_info(state: State<AppState>) -> CacheInfo {
    state.editor.cache_info()
}

#[tauri::command]
pub async fn clear_cache(state: State<'_, AppState>) -> CmdResult<CacheInfo> {
    state.editor.clear_cache().map_err(err)
}

/// Cierra la aplicación tras la confirmación del usuario.
#[tauri::command]
pub fn quit_app(app: AppHandle, state: State<AppState>, discard: bool) -> CmdResult<()> {
    state.editor.close_project(discard).map_err(err)?;
    state.allow_close.store(true, Ordering::SeqCst);
    state.editor.shutdown();
    app.exit(0);
    Ok(())
}

// --- Proyecto -----------------------------------------------------------------

#[tauri::command]
pub fn project_snapshot(app: AppHandle, state: State<AppState>) -> Option<ProjectSnapshot> {
    state.editor.snapshot().ok().map(|s| deliver(&app, s))
}

#[tauri::command]
pub fn new_project(app: AppHandle, state: State<AppState>, name: String, settings: ProjectSettings) -> CmdResult<ProjectSnapshot> {
    state.editor.new_project(&name, settings).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub async fn open_project(app: AppHandle, state: State<'_, AppState>, path: PathBuf) -> CmdResult<OpenReport> {
    state.editor.open_project(&path).map(|r| deliver_report(&app, r)).map_err(err)
}

#[tauri::command]
pub async fn save_project(app: AppHandle, state: State<'_, AppState>) -> CmdResult<ProjectSnapshot> {
    state.editor.save_project().map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub async fn save_project_as(app: AppHandle, state: State<'_, AppState>, path: PathBuf) -> CmdResult<ProjectSnapshot> {
    state.editor.save_project_as(&path).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub async fn duplicate_project(state: State<'_, AppState>, path: PathBuf) -> CmdResult<PathBuf> {
    state.editor.duplicate_project(&path).map_err(err)
}

#[tauri::command]
pub fn close_project(state: State<AppState>, discard: bool) -> CmdResult<()> {
    state.editor.close_project(discard).map_err(err)
}

#[tauri::command]
pub fn rename_project(app: AppHandle, state: State<AppState>, name: String) -> CmdResult<ProjectSnapshot> {
    state.editor.rename_project(&name).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn update_project_settings(app: AppHandle, state: State<AppState>, settings: ProjectSettings) -> CmdResult<ProjectSnapshot> {
    state.editor.update_project_settings(settings).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn undo(app: AppHandle, state: State<AppState>) -> CmdResult<ProjectSnapshot> {
    state.editor.undo().map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn redo(app: AppHandle, state: State<AppState>) -> CmdResult<ProjectSnapshot> {
    state.editor.redo().map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn list_recoveries(state: State<AppState>) -> Vec<RecoveryInfo> {
    state.editor.recoveries()
}

#[tauri::command]
pub async fn recover_project(app: AppHandle, state: State<'_, AppState>, project_id: Uuid) -> CmdResult<OpenReport> {
    state.editor.recover(project_id).map(|r| deliver_report(&app, r)).map_err(err)
}

#[tauri::command]
pub fn discard_recovery(state: State<AppState>, project_id: Uuid) {
    state.editor.discard_recovery(project_id)
}

// --- Medios -------------------------------------------------------------------

#[tauri::command]
pub fn import_media(state: State<AppState>, paths: Vec<PathBuf>, bin_id: Option<Uuid>) -> CmdResult<JobId> {
    state.editor.import(paths, bin_id).map_err(err)
}

#[tauri::command]
pub fn list_jobs(state: State<AppState>) -> Vec<JobInfo> {
    state.editor.jobs()
}

#[tauri::command]
pub fn cancel_job(state: State<AppState>, id: JobId) -> bool {
    state.editor.cancel_job(id)
}

#[tauri::command]
pub fn rename_media(app: AppHandle, state: State<AppState>, id: Uuid, name: String) -> CmdResult<ProjectSnapshot> {
    state.editor.rename_media(id, &name).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn set_favorite(app: AppHandle, state: State<AppState>, ids: Vec<Uuid>, favorite: bool) -> CmdResult<ProjectSnapshot> {
    state.editor.set_favorite(&ids, favorite).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn move_media(app: AppHandle, state: State<AppState>, ids: Vec<Uuid>, bin_id: Option<Uuid>) -> CmdResult<ProjectSnapshot> {
    state.editor.move_media_to_bin(&ids, bin_id).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn remove_media(app: AppHandle, state: State<AppState>, ids: Vec<Uuid>) -> CmdResult<ProjectSnapshot> {
    state.editor.remove_media(&ids).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn generate_proxy(state: State<AppState>, id: Uuid) -> CmdResult<JobId> {
    state.editor.generate_proxy(id).map_err(err)
}

/// Forma de onda en binario (formato AWF1), sin pasar por JSON.
#[tauri::command]
pub fn media_waveform(state: State<AppState>, id: Uuid) -> CmdResult<tauri::ipc::Response> {
    state.editor.waveform_bytes(id).map(tauri::ipc::Response::new).map_err(err)
}

#[tauri::command]
pub async fn relink_media(app: AppHandle, state: State<'_, AppState>, id: Uuid, path: PathBuf, force: bool) -> CmdResult<ProjectSnapshot> {
    state.editor.relink_media(id, &path, force).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn search_missing(state: State<AppState>, folder: PathBuf) -> CmdResult<JobId> {
    state.editor.search_missing_in_folder(folder).map_err(err)
}

#[tauri::command]
pub fn collect_media(state: State<AppState>, dest: Option<PathBuf>) -> CmdResult<JobId> {
    state.editor.collect_media(dest).map_err(err)
}

// --- Línea de tiempo ----------------------------------------------------------

/// Aplica una edición de la línea de tiempo (cada una es un paso de deshacer).
#[tauri::command]
pub fn timeline_edit(app: AppHandle, state: State<AppState>, op: TimelineOp) -> CmdResult<TimelineEditResult> {
    state
        .editor
        .timeline_edit(op)
        .map(|mut r| {
            r.snapshot = deliver(&app, r.snapshot);
            r
        })
        .map_err(err)
}

// --- Subtítulos y herramientas automáticas ---------------------------------------

#[tauri::command]
pub async fn import_subtitles(app: AppHandle, state: State<'_, AppState>, path: PathBuf) -> CmdResult<TimelineEditResult> {
    state
        .editor
        .import_subtitles(&path)
        .map(|mut r| {
            r.snapshot = deliver(&app, r.snapshot);
            r
        })
        .map_err(err)
}

#[tauri::command]
pub async fn export_subtitles(state: State<'_, AppState>, track_id: Option<Uuid>, path: PathBuf) -> CmdResult<SubtitleExport> {
    state.editor.export_subtitles(track_id, &path).map_err(err)
}

#[tauri::command]
pub fn normalize_audio(state: State<AppState>, clip_ids: Vec<Uuid>, target_lufs: f64) -> CmdResult<JobId> {
    state.editor.normalize_audio(clip_ids, target_lufs).map_err(err)
}

#[tauri::command]
pub fn remove_silences(state: State<AppState>, clip_id: Uuid, threshold_db: f64, min_silence: f64) -> CmdResult<JobId> {
    state.editor.remove_silences(clip_id, threshold_db, min_silence).map_err(err)
}

#[tauri::command]
pub fn mark_beats(state: State<AppState>, clip_id: Uuid, every: u32) -> CmdResult<JobId> {
    state.editor.mark_beats(clip_id, every).map_err(err)
}

#[tauri::command]
pub fn duck_under_voice(state: State<AppState>, clip_id: Uuid, duck_db: f64) -> CmdResult<JobId> {
    state.editor.duck_under_voice(clip_id, duck_db).map_err(err)
}

#[tauri::command]
pub fn process_clip(state: State<AppState>, clip_id: Uuid, process: astra_core::media::process::ClipProcess) -> CmdResult<JobId> {
    state.editor.process_clip(clip_id, process).map_err(err)
}

#[tauri::command]
pub fn split_scenes(state: State<AppState>, clip_id: Uuid, threshold: f64) -> CmdResult<JobId> {
    state.editor.split_scenes(clip_id, threshold).map_err(err)
}

#[tauri::command]
pub async fn capture_frame(state: State<'_, AppState>, frame: i64, path: PathBuf) -> CmdResult<PathBuf> {
    state.editor.capture_frame(frame, &path).map_err(err)
}

// --- Textos -----------------------------------------------------------------------

#[tauri::command]
pub async fn text_preview(state: State<'_, AppState>, text: TextSpec, frame_height: u32) -> CmdResult<TextPreview> {
    state.editor.text_preview(&text, frame_height).map_err(err)
}

// --- Exportación ---------------------------------------------------------------

#[tauri::command]
pub async fn export_options(state: State<'_, AppState>) -> CmdResult<Vec<ExportOption>> {
    state.editor.export_options().map_err(err)
}

#[tauri::command]
pub async fn export_check(state: State<'_, AppState>, settings: ExportSettings) -> CmdResult<ExportCheck> {
    state.editor.export_check(&settings).map_err(err)
}

#[tauri::command]
pub async fn start_export(state: State<'_, AppState>, settings: ExportSettings) -> CmdResult<ExportStarted> {
    state.editor.export(settings).map_err(err)
}

// --- Carpetas y colecciones ---------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    id: Uuid,
    snapshot: ProjectSnapshot,
}

#[tauri::command]
pub fn import_lut(app: AppHandle, state: State<AppState>, path: PathBuf) -> CmdResult<Created> {
    state.editor.import_lut(&path).map(|(id, s)| Created { id, snapshot: deliver(&app, s) }).map_err(err)
}

#[tauri::command]
pub fn lut_table(state: State<AppState>, id: Uuid) -> CmdResult<astra_core::render::lut::Lut3d> {
    state.editor.lut_table(id).map_err(err)
}

#[tauri::command]
pub fn relink_lut(app: AppHandle, state: State<AppState>, id: Uuid, path: PathBuf) -> CmdResult<ProjectSnapshot> {
    state.editor.relink_lut(id, &path).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn remove_lut(app: AppHandle, state: State<AppState>, id: Uuid) -> CmdResult<ProjectSnapshot> {
    state.editor.remove_lut(id).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn create_bin(app: AppHandle, state: State<AppState>, name: String, parent_id: Option<Uuid>) -> CmdResult<Created> {
    state
        .editor
        .create_bin(&name, parent_id)
        .map(|(id, s)| Created { id, snapshot: deliver(&app, s) })
        .map_err(err)
}

#[tauri::command]
pub fn rename_bin(app: AppHandle, state: State<AppState>, id: Uuid, name: String) -> CmdResult<ProjectSnapshot> {
    state.editor.rename_bin(id, &name).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn move_bin(app: AppHandle, state: State<AppState>, id: Uuid, parent_id: Option<Uuid>) -> CmdResult<ProjectSnapshot> {
    state.editor.move_bin(id, parent_id).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn delete_bin(app: AppHandle, state: State<AppState>, id: Uuid) -> CmdResult<ProjectSnapshot> {
    state.editor.delete_bin(id).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn create_collection(app: AppHandle, state: State<AppState>, name: String, media_ids: Vec<Uuid>) -> CmdResult<Created> {
    state
        .editor
        .create_collection(&name, &media_ids)
        .map(|(id, s)| Created { id, snapshot: deliver(&app, s) })
        .map_err(err)
}

#[tauri::command]
pub fn rename_collection(app: AppHandle, state: State<AppState>, id: Uuid, name: String) -> CmdResult<ProjectSnapshot> {
    state.editor.rename_collection(id, &name).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn delete_collection(app: AppHandle, state: State<AppState>, id: Uuid) -> CmdResult<ProjectSnapshot> {
    state.editor.delete_collection(id).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn add_to_collection(app: AppHandle, state: State<AppState>, id: Uuid, media_ids: Vec<Uuid>) -> CmdResult<ProjectSnapshot> {
    state.editor.add_to_collection(id, &media_ids).map(|s| deliver(&app, s)).map_err(err)
}

#[tauri::command]
pub fn remove_from_collection(app: AppHandle, state: State<AppState>, id: Uuid, media_ids: Vec<Uuid>) -> CmdResult<ProjectSnapshot> {
    state.editor.remove_from_collection(id, &media_ids).map(|s| deliver(&app, s)).map_err(err)
}
