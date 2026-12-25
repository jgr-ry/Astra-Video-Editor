//! Fachada del núcleo: todo lo que la interfaz puede hacer pasa por aquí.
//!
//! `Editor` es barato de clonar y seguro entre hilos. La capa de Tauri expone
//! sus métodos como comandos; las pruebas de integración lo usan directamente.

use crate::cancel::CancelToken;
use crate::events::{EventSink, Notice, NoticeLevel, ProjectChanged};
use crate::ffmpeg::{EncoderCatalog, FfmpegTools};
use crate::jobs::{JobId, JobInfo, JobKind, JobManager};
use crate::media::assets::{self, CacheDirs};
use crate::media::process::{self, ClipProcess};
use crate::media::{probe, relink, scan, Fingerprint, MediaItem, MediaKind, MediaRuntime, PreviewSupport};
use crate::project::{format, templates, Bin, Collection, Project, ProjectSettings};
use crate::recent::{RecentProject, RecentStore};
use crate::recovery::{RecoveryInfo, RecoveryStore};
use crate::render::{self, presets::ExportOption, ExportCheck, ExportSettings};
use crate::session::{ProjectSnapshot, Session};
use crate::settings::{AppSettings, SettingsStore};
use crate::timeline::ops::{OpOutcome, TimelineOp};
use crate::timeline::style::TextSpec;
use crate::timeline::{self, TimeBase, TrackKind};
use crate::{AstraError, Result};
use chrono::Utc;
use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const UNTITLED_NAME: &str = "Proyecto sin título";

/// Carpetas que usa la aplicación.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Ajustes y proyectos recientes.
    pub config_dir: PathBuf,
    /// Copias de recuperación y registros.
    pub data_dir: PathBuf,
    /// Miniaturas, formas de onda y proxies (se puede borrar sin perder nada).
    pub cache_dir: PathBuf,
    /// Carpetas donde buscar FFmpeg antes que en el PATH (recursos de la app…).
    pub ffmpeg_search_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub app_version: String,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_error: Option<String>,
    /// `None` mientras se detectan los codificadores en segundo plano.
    pub encoders: Option<EncoderCatalog>,
    pub cache_dir: PathBuf,
    pub data_dir: PathBuf,
}

/// Resultado de abrir un proyecto.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenReport {
    pub snapshot: ProjectSnapshot,
    /// Medios cuyo archivo no se encuentra.
    pub missing: Vec<Uuid>,
    /// Medios reubicados automáticamente (se movió la carpeta del proyecto).
    pub relocated: Vec<Uuid>,
    /// Copia de recuperación más reciente que el archivo, si existe.
    pub recovery: Option<RecoveryInfo>,
}

/// Resultado de una edición de la línea de tiempo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEditResult {
    pub outcome: OpOutcome,
    pub snapshot: ProjectSnapshot,
}

/// Resultado de exportar subtítulos.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleExport {
    pub path: PathBuf,
    pub count: usize,
}

/// Texto rasterizado para la vista previa.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPreview {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Altura del cuadro para la que se rasterizó (el tamaño relativo es `height / frame_height`).
    pub frame_height: u32,
    /// Zonas de los caracteres (para la aparición letra a letra).
    #[serde(default)]
    pub units: Vec<timeline::style::RevealUnit>,
}

/// Exportación en marcha.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportStarted {
    pub job_id: JobId,
    /// Ruta final (con la extensión del formato).
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    pub path: PathBuf,
    pub bytes: u64,
}

/// Margen que se procesa antes y después de un clip (para poder alargarlo después).
const PROCESS_HANDLE_US: i64 = 2_000_000;

struct Shared {
    paths: AppPaths,
    cache: CacheDirs,
    sink: Arc<dyn EventSink>,
    jobs: JobManager,
    tools: Option<FfmpegTools>,
    tools_error: Option<String>,
    encoders: OnceLock<EncoderCatalog>,
    session: Mutex<Option<Session>>,
    settings_store: SettingsStore,
    settings: Mutex<AppSettings>,
    recent: RecentStore,
    recovery: RecoveryStore,
    shutdown: AtomicBool,
}

#[derive(Clone)]
pub struct Editor(Arc<Shared>);

impl Editor {
    /// Crea el editor. No falla si falta FFmpeg: la aplicación arranca y lo explica.
    pub fn new(paths: AppPaths, sink: Arc<dyn EventSink>) -> Self {
        let (tools, tools_error) = match FfmpegTools::locate(&paths.ffmpeg_search_dirs) {
            Ok(t) => {
                log::info!("FFmpeg: {} ({})", t.version, t.ffmpeg.display());
                (Some(t), None)
            }
            Err(e) => {
                log::error!("{e}");
                (None, Some(e.to_string()))
            }
        };
        Self::with_tools(paths, sink, tools, tools_error)
    }

    pub fn with_tools(paths: AppPaths, sink: Arc<dyn EventSink>, tools: Option<FfmpegTools>, tools_error: Option<String>) -> Self {
        remove_old_export_leftovers(&paths.cache_dir.join("export-tmp"));
        let settings_store = SettingsStore::new(&paths.config_dir);
        let settings = settings_store.load();
        let editor = Self(Arc::new(Shared {
            cache: CacheDirs::new(&paths.cache_dir),
            recent: RecentStore::new(&paths.config_dir),
            recovery: RecoveryStore::new(&paths.data_dir),
            jobs: JobManager::new(sink.clone()),
            settings: Mutex::new(settings),
            settings_store,
            session: Mutex::new(None),
            encoders: OnceLock::new(),
            shutdown: AtomicBool::new(false),
            tools,
            tools_error,
            sink,
            paths,
        }));
        editor.start_encoder_detection();
        editor.start_autosave_loop();
        editor
    }

    fn start_encoder_detection(&self) {
        let shared = Arc::downgrade(&self.0);
        std::thread::Builder::new()
            .name("astra-encoders".into())
            .spawn(move || {
                let Some(s) = shared.upgrade() else { return };
                let catalog = match &s.tools {
                    Some(tools) => EncoderCatalog::detect(tools),
                    None => EncoderCatalog::default(),
                };
                let _ = s.encoders.set(catalog);
            })
            .expect("hilo de detección de codificadores");
    }

    /// Hilo de autoguardado: escribe una copia de recuperación cuando hay cambios.
    fn start_autosave_loop(&self) {
        let weak: Weak<Shared> = Arc::downgrade(&self.0);
        std::thread::Builder::new()
            .name("astra-autosave".into())
            .spawn(move || {
                let mut last = Instant::now();
                let mut last_revision = 0u64;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let Some(shared) = weak.upgrade() else { return };
                    if shared.shutdown.load(Ordering::SeqCst) {
                        return;
                    }
                    let (enabled, interval) = {
                        let s = shared.settings.lock();
                        (s.autosave_enabled, s.autosave_interval_secs)
                    };
                    if !enabled || last.elapsed() < Duration::from_secs(interval as u64) {
                        continue;
                    }
                    last = Instant::now();
                    let editor = Editor(shared);
                    match editor.autosave_if_needed(last_revision) {
                        Ok(Some(rev)) => last_revision = rev,
                        Ok(None) => {}
                        Err(e) => log::error!("Autoguardado fallido: {e}"),
                    }
                }
            })
            .expect("hilo de autoguardado");
    }

    /// Detiene los hilos auxiliares y cancela los trabajos. Llamar al cerrar la app.
    pub fn shutdown(&self) {
        self.0.shutdown.store(true, Ordering::SeqCst);
        self.0.jobs.cancel_all();
    }

    // -----------------------------------------------------------------------
    // Utilidades internas
    // -----------------------------------------------------------------------

    fn tools(&self) -> Result<&FfmpegTools> {
        self.0.tools.as_ref().ok_or(AstraError::FfmpegMissing)
    }

    fn emit_changed(&self, revision: u64) {
        self.0.sink.project_changed(ProjectChanged { revision });
    }

    fn notice(&self, level: NoticeLevel, title: impl Into<String>, detail: Option<String>) {
        self.0.sink.notice(Notice {
            level,
            title: title.into(),
            detail,
        });
    }

    fn with_session<T>(&self, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let mut guard = self.0.session.lock();
        let session = guard.as_mut().ok_or(AstraError::NoProject)?;
        f(session)
    }

    /// Aplica un cambio deshacible y devuelve la instantánea resultante.
    fn edit<T>(&self, label: &str, f: impl FnOnce(&mut Project) -> Result<T>) -> Result<(T, ProjectSnapshot)> {
        let cache = self.0.cache.clone();
        let (value, snapshot) = self.with_session(|s| {
            let v = s.mutate(label, None, f)?;
            s.fill_missing_runtime(&cache);
            Ok((v, s.snapshot()))
        })?;
        self.emit_changed(snapshot.revision);
        Ok((value, snapshot))
    }

    fn ensure_can_replace_session(&self) -> Result<()> {
        if let Some(s) = self.0.session.lock().as_ref() {
            if s.is_dirty() {
                return Err(AstraError::UnsavedChanges);
            }
        }
        Ok(())
    }

    /// Sustituye la sesión actual, cancelando los trabajos de la anterior.
    fn install_session(&self, mut session: Session) -> ProjectSnapshot {
        self.0.jobs.cancel_all_but_exports();
        session.refresh_runtime(&self.0.cache);
        let previous = self.0.session.lock().replace(session);
        let snapshot = self.snapshot().expect("sesión recién instalada");
        // Cierre limpio del proyecto anterior: su copia de recuperación ya no hace falta. Si es el
        // mismo proyecto (se acaba de recuperar), la copia se conserva hasta que se guarde.
        if let Some(prev) = previous.filter(|p| p.project.id != snapshot.project.id) {
            self.0.recovery.remove(prev.project.id);
        }
        self.emit_changed(snapshot.revision);
        snapshot
    }

    // -----------------------------------------------------------------------
    // Información general
    // -----------------------------------------------------------------------

    pub fn capabilities(&self) -> Capabilities {
        Capabilities {
            app_version: crate::APP_VERSION.to_string(),
            ffmpeg_version: self.0.tools.as_ref().map(|t| t.version.clone()),
            ffmpeg_error: self.0.tools_error.clone(),
            encoders: self.0.encoders.get().cloned(),
            cache_dir: self.0.paths.cache_dir.clone(),
            data_dir: self.0.paths.data_dir.clone(),
        }
    }

    pub fn templates(&self) -> Vec<templates::ProjectTemplate> {
        templates::templates()
    }

    pub fn settings(&self) -> AppSettings {
        self.0.settings.lock().clone()
    }

    pub fn update_settings(&self, settings: AppSettings) -> Result<AppSettings> {
        let settings = settings.sanitized();
        self.0.settings_store.save(&settings)?;
        *self.0.settings.lock() = settings.clone();
        Ok(settings)
    }

    pub fn recent_projects(&self) -> Vec<RecentProject> {
        self.0.recent.list()
    }

    pub fn remove_recent(&self, path: &Path) -> Result<Vec<RecentProject>> {
        self.0.recent.remove(path)?;
        Ok(self.0.recent.list())
    }

    pub fn jobs(&self) -> Vec<JobInfo> {
        self.0.jobs.list()
    }

    pub fn cancel_job(&self, id: JobId) -> bool {
        self.0.jobs.cancel(id)
    }

    pub fn job_manager(&self) -> &JobManager {
        &self.0.jobs
    }

    pub fn cache_dirs(&self) -> &CacheDirs {
        &self.0.cache
    }

    pub fn cache_info(&self) -> CacheInfo {
        CacheInfo {
            path: self.0.paths.cache_dir.clone(),
            bytes: self.0.cache.size_bytes(),
        }
    }

    /// Vacía la caché y regenera las miniaturas y formas de onda del proyecto abierto.
    pub fn clear_cache(&self) -> Result<CacheInfo> {
        if self.0.jobs.is_exporting() {
            return Err(AstraError::InvalidInput("Hay una exportación en marcha: espera a que termine para vaciar la caché.".into()));
        }
        self.0.jobs.cancel_all();
        self.0.jobs.wait_idle(Duration::from_secs(10));
        self.0.cache.clear()?;
        let cache = self.0.cache.clone();
        let revision = self.with_session(|s| {
            s.refresh_runtime(&cache);
            s.touch();
            Ok(s.revision())
        });
        if let Ok(rev) = revision {
            self.emit_changed(rev);
            self.schedule_assets_for_all();
        }
        Ok(self.cache_info())
    }

    // -----------------------------------------------------------------------
    // Proyectos
    // -----------------------------------------------------------------------

    pub fn snapshot(&self) -> Result<ProjectSnapshot> {
        self.with_session(|s| Ok(s.snapshot()))
    }

    pub fn has_project(&self) -> bool {
        self.0.session.lock().is_some()
    }

    pub fn new_project(&self, name: &str, settings: ProjectSettings) -> Result<ProjectSnapshot> {
        settings.validate()?;
        self.ensure_can_replace_session()?;
        let name = if name.trim().is_empty() { UNTITLED_NAME } else { name.trim() };
        let project = Project::new(name, settings);
        // Un proyecto recién creado no tiene cambios: cerrarlo no debe pedir confirmación.
        Ok(self.install_session(Session::new(project, None, true)))
    }

    pub fn open_project(&self, path: &Path) -> Result<OpenReport> {
        self.ensure_can_replace_session()?;
        let project = format::load(path)?;
        let project_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut session = Session::new(project, Some(path.to_path_buf()), true);

        // Medios ausentes: intenta reubicarlos por ruta relativa (carpeta movida).
        let mut relocated = Vec::new();
        let mut missing = Vec::new();
        let candidates: Vec<(Uuid, Option<PathBuf>)> = session
            .project
            .media
            .iter()
            .filter(|m| !m.path.is_file())
            .map(|m| (m.id, relink::resolve_relative(m, &project_dir)))
            .collect();
        for (id, found) in candidates {
            match found {
                Some(new_path) => relocated.push((id, new_path)),
                None => missing.push(id),
            }
        }
        // Las LUT ausentes, igual (no cuentan como medios ausentes: se avisa al exportar).
        let luts: Vec<(Uuid, PathBuf)> = session
            .project
            .luts
            .iter()
            .filter(|l| !l.path.is_file())
            .filter_map(|l| {
                let c = project_dir.join(l.relative_path.as_ref()?);
                (c.is_file() && Fingerprint::compute(&c).ok().as_ref() == Some(&l.fingerprint)).then_some((l.id, c))
            })
            .collect();
        if !luts.is_empty() {
            session.mutate_untracked(|p| {
                for (id, path) in &luts {
                    if let Some(l) = p.luts.iter_mut().find(|l| l.id == *id) {
                        l.path = path.clone();
                    }
                }
            });
        }
        if !relocated.is_empty() {
            session.mutate_untracked(|p| {
                for (id, new_path) in &relocated {
                    if let Some(m) = p.media_mut(*id) {
                        m.path = new_path.clone();
                    }
                }
            });
        }

        let recovery = self
            .0
            .recovery
            .get(session.project.id)
            .filter(crate::recovery::is_newer_than_original);
        let name = session.project.name.clone();
        let snapshot = self.install_session(session);
        if let Err(e) = self.0.recent.add(path, &name) {
            log::warn!("No se pudo actualizar la lista de recientes: {e}");
        }
        self.schedule_assets_for_all();
        Ok(OpenReport {
            snapshot,
            missing,
            relocated: relocated.into_iter().map(|(id, _)| id).collect(),
            recovery,
        })
    }

    /// Guarda en el archivo actual. Falla con `ProjectNotSaved` si nunca se guardó
    /// (la interfaz debe pedir una ruta y llamar a [`Editor::save_project_as`]).
    pub fn save_project(&self) -> Result<ProjectSnapshot> {
        let path = self
            .with_session(|s| Ok(s.path.clone()))?
            .ok_or(AstraError::ProjectNotSaved)?;
        self.save_to(&path, false)
    }

    pub fn save_project_as(&self, path: &Path) -> Result<ProjectSnapshot> {
        let path = format::with_project_extension(path);
        self.save_to(&path, true)
    }

    fn save_to(&self, path: &Path, rename_untitled: bool) -> Result<ProjectSnapshot> {
        let project_dir = path
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| AstraError::InvalidInput("ruta de guardado inválida".into()))?;
        let (snapshot, id, name) = self.with_session(|s| {
            let mut to_save = s.project.clone();
            if rename_untitled && to_save.name == UNTITLED_NAME {
                if let Some(stem) = path.file_stem() {
                    to_save.name = stem.to_string_lossy().into_owned();
                }
            }
            prepare_for_save(&mut to_save, &project_dir);
            format::save(&to_save, path, true)?;
            // El contenido guardado (nombre, rutas relativas) pasa a ser el actual.
            s.project.name = to_save.name.clone();
            s.project.modified_at = to_save.modified_at;
            s.project.app_version = to_save.app_version.clone();
            for (live, saved) in s.project.media.iter_mut().zip(&to_save.media) {
                live.relative_path = saved.relative_path.clone();
            }
            for (live, saved) in s.project.luts.iter_mut().zip(&to_save.luts) {
                live.relative_path = saved.relative_path.clone();
            }
            s.path = Some(path.to_path_buf());
            s.mark_saved();
            Ok((s.snapshot(), s.project.id, s.project.name.clone()))
        })?;
        self.0.recovery.remove(id);
        if let Err(e) = self.0.recent.add(path, &name) {
            log::warn!("No se pudo actualizar la lista de recientes: {e}");
        }
        self.emit_changed(snapshot.revision);
        Ok(snapshot)
    }

    /// Guarda una copia independiente del proyecto (nuevo identificador) sin cambiar el abierto.
    pub fn duplicate_project(&self, path: &Path) -> Result<PathBuf> {
        let path = format::with_project_extension(path);
        let project_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut copy = self.with_session(|s| Ok(s.project.clone()))?;
        copy.id = Uuid::new_v4();
        copy.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{} (copia)", copy.name));
        copy.created_at = Utc::now();
        prepare_for_save(&mut copy, &project_dir);
        format::save(&copy, &path, false)?;
        Ok(path)
    }

    /// Cierra el proyecto. Con `discard = false` falla si hay cambios sin guardar.
    pub fn close_project(&self, discard: bool) -> Result<()> {
        let mut guard = self.0.session.lock();
        if let Some(s) = guard.as_ref() {
            if s.is_dirty() && !discard {
                return Err(AstraError::UnsavedChanges);
            }
            self.0.recovery.remove(s.project.id);
        }
        *guard = None;
        drop(guard);
        self.0.jobs.cancel_all_but_exports();
        self.emit_changed(0);
        Ok(())
    }

    pub fn update_project_settings(&self, settings: ProjectSettings) -> Result<ProjectSnapshot> {
        settings.validate()?;
        Ok(self
            .edit("Cambiar ajustes del proyecto", |p| {
                // Al cambiar la frecuencia, los clips conservan su tiempo real.
                let media = timeline::media_lookup(&p.media);
                p.timeline.retime(TimeBase::new(p.settings.frame_rate), TimeBase::new(settings.frame_rate), &media);
                p.settings = settings;
                p.timeline.validate(&media, TimeBase::new(p.settings.frame_rate))?;
                Ok(())
            })?
            .1)
    }

    /// Aplica una edición de la línea de tiempo (un paso de deshacer).
    pub fn timeline_edit(&self, op: TimelineOp) -> Result<TimelineEditResult> {
        let cache = self.0.cache.clone();
        let (outcome, snapshot) = self.with_session(|s| {
            let outcome = s.mutate_labeled(None, |p| {
                let media = timeline::media_lookup(&p.media);
                let ctx = timeline::ops::Ctx { media: &media, tb: TimeBase::new(p.settings.frame_rate) };
                let out = timeline::ops::apply(&mut p.timeline, op, &ctx)?;
                let label = out.label.clone();
                Ok((out, label))
            })?;
            s.fill_missing_runtime(&cache);
            Ok((outcome, s.snapshot()))
        })?;
        self.emit_changed(snapshot.revision);
        Ok(TimelineEditResult { outcome, snapshot })
    }

    pub fn rename_project(&self, name: &str) -> Result<ProjectSnapshot> {
        let name = non_empty(name, "El nombre del proyecto no puede estar vacío.")?;
        Ok(self
            .edit("Renombrar proyecto", |p| {
                p.name = name;
                Ok(())
            })?
            .1)
    }

    pub fn undo(&self) -> Result<ProjectSnapshot> {
        self.history_step(Session::undo)
    }

    pub fn redo(&self) -> Result<ProjectSnapshot> {
        self.history_step(Session::redo)
    }

    fn history_step(&self, step: fn(&mut Session) -> bool) -> Result<ProjectSnapshot> {
        let cache = self.0.cache.clone();
        let snapshot = self.with_session(|s| {
            step(s);
            s.fill_missing_runtime(&cache);
            Ok(s.snapshot())
        })?;
        self.emit_changed(snapshot.revision);
        Ok(snapshot)
    }

    // -----------------------------------------------------------------------
    // Recuperación
    // -----------------------------------------------------------------------

    /// Escribe la copia de recuperación si el proyecto cambió desde `last_revision`.
    /// Devuelve la revisión guardada o `None` si no hacía falta.
    pub fn autosave_if_needed(&self, last_revision: u64) -> Result<Option<u64>> {
        let pending = {
            let guard = self.0.session.lock();
            match guard.as_ref() {
                // La revisión empieza de nuevo en cada proyecto: si coincide con la última copiada
                // pero este no tiene copia, es que la última era de otro.
                Some(s)
                    if s.is_dirty()
                        && (s.revision() != last_revision || self.0.recovery.get(s.project.id).is_none()) =>
                {
                    Some((s.project.clone(), s.path.clone(), s.revision()))
                }
                _ => None,
            }
        };
        let Some((project, path, revision)) = pending else {
            return Ok(None);
        };
        self.0.recovery.write(&project, path.as_deref())?;
        // Si mientras se escribía se guardó o se cerró el proyecto, la copia ya no vale: al volver a
        // abrir Astra se ofrecería una versión anterior a la guardada (o algo que se descartó).
        {
            let guard = self.0.session.lock();
            if !guard.as_ref().is_some_and(|s| s.project.id == project.id && s.is_dirty()) {
                self.0.recovery.remove(project.id);
                return Ok(None);
            }
        }
        log::debug!("Copia de recuperación escrita (revisión {revision})");
        Ok(Some(revision))
    }

    /// Copias de recuperación pendientes (tras un cierre inesperado).
    pub fn recoveries(&self) -> Vec<RecoveryInfo> {
        let open = self.0.session.lock().as_ref().map(|s| s.project.id);
        self.0.recovery.list_offerable(open)
    }

    /// Abre una copia de recuperación. Queda marcada con cambios sin guardar y,
    /// al guardar, sustituye al archivo original.
    pub fn recover(&self, project_id: Uuid) -> Result<OpenReport> {
        self.ensure_can_replace_session()?;
        let (project, info) = self.0.recovery.load(project_id)?;
        let session = Session::new(project, info.original_path.clone(), false);
        let snapshot = self.install_session(session);
        // install_session borra la copia de la sesión anterior, no la de esta. Se
        // conserva hasta que el usuario guarde, por si vuelve a fallar algo.
        let missing = snapshot
            .media_runtime
            .iter()
            .filter(|(_, r)| !r.online)
            .map(|(id, _)| *id)
            .collect();
        self.schedule_assets_for_all();
        Ok(OpenReport {
            snapshot,
            missing,
            relocated: Vec::new(),
            recovery: None,
        })
    }

    pub fn discard_recovery(&self, project_id: Uuid) {
        self.0.recovery.remove(project_id);
    }

    // -----------------------------------------------------------------------
    // Importación
    // -----------------------------------------------------------------------

    /// Importa archivos y carpetas en segundo plano. Los medios aparecen en la
    /// biblioteca a medida que se analizan; toda la importación es un único paso
    /// de deshacer.
    pub fn import(&self, paths: Vec<PathBuf>, bin_id: Option<Uuid>) -> Result<JobId> {
        self.tools()?;
        let project_id = self.with_session(|s| {
            if let Some(b) = bin_id {
                s.project.bin(b).ok_or_else(|| AstraError::UnknownId(b.to_string()))?;
            }
            Ok(s.project.id)
        })?;
        if paths.is_empty() {
            return Err(AstraError::InvalidInput("No se seleccionó ningún archivo.".into()));
        }
        let editor = self.clone();
        let label = if paths.len() == 1 {
            format!("Importando {}", display_name(&paths[0]))
        } else {
            format!("Importando {} elementos", paths.len())
        };
        Ok(self
            .0
            .jobs
            .spawn(JobKind::Import, label, None, move |ctx| editor.run_import(ctx, paths, bin_id, project_id)))
    }

    fn run_import(&self, ctx: &crate::jobs::JobContext, paths: Vec<PathBuf>, bin_id: Option<Uuid>, project_id: Uuid) -> Result<()> {
        let tools = self.tools()?.clone();
        let absolute: Vec<PathBuf> = paths.iter().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone())).collect();
        let (files, truncated) = scan::expand_import_paths(&absolute);
        let group = format!("import-{}", ctx.id);
        let total = files.len().max(1);
        let mut imported = 0usize;
        let mut duplicates: Vec<String> = Vec::new();
        let mut failures: Vec<String> = Vec::new();

        for (i, file) in files.iter().enumerate() {
            ctx.check()?;
            let name = display_name(file);
            ctx.progress(Some(i as f64 / total as f64), Some(name.clone()));

            let result = (|| -> Result<Option<MediaItem>> {
                let fingerprint = Fingerprint::compute(file)?;
                let already = self.with_session(|s| {
                    if s.project.id != project_id {
                        return Err(AstraError::Cancelled); // el proyecto cambió durante la importación
                    }
                    Ok(s.project.media.iter().any(|m| m.fingerprint == fingerprint || same_file(&m.path, file)))
                })?;
                if already {
                    return Ok(None);
                }
                let probed = probe::probe(&tools, file, &ctx.cancel)?;
                Ok(Some(MediaItem {
                    id: Uuid::new_v4(),
                    name: name.clone(),
                    path: file.clone(),
                    relative_path: None,
                    kind: probed.kind,
                    fingerprint,
                    info: probed.info,
                    bin_id,
                    favorite: false,
                    imported_at: Utc::now(),
                }))
            })();

            match result {
                Ok(Some(item)) => {
                    let cache = self.0.cache.clone();
                    let item_id = item.id;
                    let added = self.with_session(|s| {
                        if s.project.id != project_id {
                            return Err(AstraError::Cancelled);
                        }
                        s.mutate("Importar medios", Some(&group), |p| {
                            // La carpeta pudo borrarse mientras se importaba.
                            let mut item = item;
                            if item.bin_id.is_some_and(|b| p.bin(b).is_none()) {
                                item.bin_id = None;
                            }
                            p.media.push(item);
                            Ok(())
                        })?;
                        s.refresh_media_runtime(item_id, &cache);
                        Ok(s.revision())
                    })?;
                    imported += 1;
                    self.emit_changed(added);
                    self.schedule_assets(item_id);
                }
                Ok(None) => duplicates.push(name),
                Err(AstraError::Cancelled) => return Err(AstraError::Cancelled),
                Err(e) => failures.push(format!("{name}: {e}")),
            }
        }
        ctx.progress(Some(1.0), None);
        self.report_import(imported, &duplicates, &failures, truncated);
        Ok(())
    }

    fn report_import(&self, imported: usize, duplicates: &[String], failures: &[String], truncated: bool) {
        if !duplicates.is_empty() {
            self.notice(
                NoticeLevel::Info,
                format!("{} archivo(s) ya estaban en la biblioteca", duplicates.len()),
                Some(summarize(duplicates)),
            );
        }
        if !failures.is_empty() {
            self.notice(
                NoticeLevel::Warning,
                format!("No se pudieron importar {} archivo(s)", failures.len()),
                Some(summarize(failures)),
            );
        }
        if truncated {
            self.notice(
                NoticeLevel::Warning,
                "La carpeta tenía demasiados archivos",
                Some(format!("Solo se importaron los primeros {}.", scan::MAX_FILES_PER_FOLDER_IMPORT)),
            );
        }
        log::info!("Importación terminada: {imported} nuevos, {} duplicados, {} fallidos", duplicates.len(), failures.len());
    }

    // -----------------------------------------------------------------------
    // Recursos derivados (miniaturas, formas de onda, proxies)
    // -----------------------------------------------------------------------

    fn schedule_assets_for_all(&self) {
        let ids: Vec<Uuid> = self
            .0
            .session
            .lock()
            .as_ref()
            .map(|s| s.project.media.iter().map(|m| m.id).collect())
            .unwrap_or_default();
        for id in ids {
            self.schedule_assets(id);
        }
    }

    /// Lanza los trabajos que falten para un medio (sin duplicar los que ya estén en marcha).
    pub fn schedule_assets(&self, media_id: Uuid) {
        if self.0.tools.is_none() {
            return;
        }
        let Some((item, runtime)) = self.media_with_runtime(media_id) else { return };
        if !runtime.online {
            return;
        }
        let auto_proxy = self.0.settings.lock().auto_proxy;
        if item.kind != MediaKind::Audio && runtime.thumbnail.is_none() {
            self.spawn_thumbnail(&item);
        }
        if item.info.audio.is_some() && item.kind != MediaKind::Image && runtime.waveform.is_none() {
            self.spawn_waveform(&item);
        }
        if item.kind == MediaKind::Video && runtime.filmstrip.is_none() {
            self.spawn_filmstrip(&item);
        }
        if auto_proxy && runtime.preview == PreviewSupport::NeedsProxy && runtime.proxy.is_none() {
            self.spawn_proxy(&item);
        }
    }

    fn media_with_runtime(&self, id: Uuid) -> Option<(MediaItem, MediaRuntime)> {
        let guard = self.0.session.lock();
        let s = guard.as_ref()?;
        let item = s.project.media(id)?.clone();
        let runtime = s.runtime.get(&id).cloned().unwrap_or_else(|| crate::session::compute_runtime(&item, &self.0.cache));
        Some((item, runtime))
    }

    /// Tras generar un recurso: actualiza el estado del medio y avisa a la interfaz.
    fn asset_ready(&self, media_id: Uuid) {
        let cache = self.0.cache.clone();
        if let Ok(rev) = self.with_session(|s| {
            s.refresh_media_runtime(media_id, &cache);
            s.touch();
            Ok(s.revision())
        }) {
            self.emit_changed(rev);
        }
    }

    fn spawn_thumbnail(&self, item: &MediaItem) {
        if self.0.jobs.is_active(JobKind::Thumbnail, item.id) {
            return;
        }
        let (editor, item) = (self.clone(), item.clone());
        self.0.jobs.spawn(JobKind::Thumbnail, format!("Miniatura de {}", item.name), Some(item.id), move |ctx| {
            let dest = editor.0.cache.thumbnail_path(&item.fingerprint);
            assets::generate_thumbnail(editor.tools()?, &item.path, item.kind, &item.info, &dest, &ctx.cancel)?;
            editor.asset_ready(item.id);
            Ok(())
        });
    }

    fn spawn_filmstrip(&self, item: &MediaItem) {
        if self.0.jobs.is_active(JobKind::Filmstrip, item.id) {
            return;
        }
        let (editor, item) = (self.clone(), item.clone());
        self.0.jobs.spawn(JobKind::Filmstrip, format!("Fotogramas de {}", item.name), Some(item.id), move |ctx| {
            let dest = editor.0.cache.filmstrip_path(&item.fingerprint);
            assets::generate_filmstrip(editor.tools()?, &item.path, &item.info, &dest, &ctx.cancel)?;
            editor.asset_ready(item.id);
            Ok(())
        });
    }

    fn spawn_waveform(&self, item: &MediaItem) {
        if self.0.jobs.is_active(JobKind::Waveform, item.id) {
            return;
        }
        let (editor, item) = (self.clone(), item.clone());
        self.0.jobs.spawn(JobKind::Waveform, format!("Forma de onda de {}", item.name), Some(item.id), move |ctx| {
            let dest = editor.0.cache.waveform_path(&item.fingerprint);
            assets::generate_waveform(editor.tools()?, &item.path, item.info.duration, &dest, &ctx.cancel, |f| {
                ctx.progress(Some(f), None)
            })?;
            editor.asset_ready(item.id);
            Ok(())
        });
    }

    fn spawn_proxy(&self, item: &MediaItem) -> JobId {
        if let Some(existing) = self
            .0
            .jobs
            .list()
            .into_iter()
            .find(|j| j.kind == JobKind::Proxy && j.media_id == Some(item.id) && matches!(j.state, crate::jobs::JobState::Queued | crate::jobs::JobState::Running))
        {
            return existing.id;
        }
        let (editor, item) = (self.clone(), item.clone());
        self.0.jobs.spawn(JobKind::Proxy, format!("Proxy de {}", item.name), Some(item.id), move |ctx| {
            let encoders = editor.wait_for_encoders(&ctx.cancel)?;
            assets::generate_proxy(
                editor.tools()?,
                encoders.proxy.as_ref(),
                assets::AssetSource::of(&item),
                &editor.0.cache.proxies(),
                &ctx.cancel,
                |f| ctx.progress(Some(f), None),
            )?;
            editor.asset_ready(item.id);
            Ok(())
        })
    }

    fn wait_for_encoders(&self, cancel: &CancelToken) -> Result<EncoderCatalog> {
        loop {
            if let Some(c) = self.0.encoders.get() {
                return Ok(c.clone());
            }
            cancel.check()?;
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Genera (o regenera) el proxy de previsualización de un medio.
    pub fn generate_proxy(&self, media_id: Uuid) -> Result<JobId> {
        self.tools()?;
        let (item, runtime) = self.media_with_runtime(media_id).ok_or_else(|| AstraError::UnknownId(media_id.to_string()))?;
        if !runtime.online {
            return Err(AstraError::NotFound(item.path));
        }
        Ok(self.spawn_proxy(&item))
    }

    /// Lee la forma de onda de un medio (formato binario `AWF1`, ver `docs/PROJECT_FORMAT.md`).
    pub fn waveform_bytes(&self, media_id: Uuid) -> Result<Vec<u8>> {
        let (item, _) = self.media_with_runtime(media_id).ok_or_else(|| AstraError::UnknownId(media_id.to_string()))?;
        let path = self.0.cache.waveform_path(&item.fingerprint);
        std::fs::read(&path).map_err(|_| AstraError::NotFound(path))
    }

    // -----------------------------------------------------------------------
    // Subtítulos
    // -----------------------------------------------------------------------

    /// Importa un archivo SRT o WebVTT como textos en una pista nueva.
    pub fn import_subtitles(&self, path: &Path) -> Result<TimelineEditResult> {
        let bytes = std::fs::read(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => AstraError::NotFound(path.to_path_buf()),
            _ => AstraError::Io(e),
        })?;
        let cues = crate::subtitles::parse(&crate::subtitles::decode(&bytes))?;
        let rate = self.with_session(|s| Ok(s.project.settings.frame_rate))?;
        let tb = TimeBase::new(rate);
        let style = TextSpec {
            size: 0.05,
            bold: false,
            background: true,
            background_opacity: 0.55,
            shadow: false,
            ..TextSpec::default()
        };
        let items = cues
            .into_iter()
            .map(|c| {
                let start = tb.us_to_frames_round(c.start_ms * 1000);
                let end = tb.us_to_frames_round(c.end_ms * 1000).max(start + 1);
                timeline::ops::TextItem { text: TextSpec { content: c.text, ..style.clone() }, start, duration: end - start }
            })
            .collect();
        let mut look = timeline::style::Look::default();
        look.transform.y = 0.38;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Subtítulos".into());
        self.timeline_edit(TimelineOp::AddTextTrack { name: format!("Subtítulos: {name}"), items, look: Some(look) })
    }

    /// Exporta como SRT los textos de una pista (por defecto, la que más textos tiene).
    pub fn export_subtitles(&self, track_id: Option<Uuid>, path: &Path) -> Result<SubtitleExport> {
        let project = self.with_session(|s| Ok(s.project.clone()))?;
        let tb = TimeBase::new(project.settings.frame_rate);
        let texts = |t: &timeline::Track| t.clips.iter().filter(|c| c.text().is_some()).count();
        let track = match track_id {
            Some(id) => project.timeline.track(id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?,
            None => project.timeline.tracks.iter().max_by_key(|t| texts(t)).filter(|t| texts(t) > 0).ok_or_else(|| AstraError::InvalidInput("No hay textos en la línea de tiempo.".into()))?,
        };
        let cues: Vec<crate::subtitles::Cue> = track
            .clips
            .iter()
            .filter_map(|c| {
                let t = c.text()?;
                Some(crate::subtitles::Cue { start_ms: tb.frames_to_us(c.start) / 1000, end_ms: tb.frames_to_us(c.end()) / 1000, text: t.content.clone() })
            })
            .collect();
        if cues.is_empty() {
            return Err(AstraError::InvalidInput("Esa pista no tiene textos.".into()));
        }
        let mut out = path.to_path_buf();
        if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")) {
            let mut s = out.into_os_string();
            s.push(".srt");
            out = PathBuf::from(s);
        }
        if project.media.iter().any(|m| m.path == out) {
            return Err(AstraError::InvalidInput("Astra nunca sobrescribe los originales: elige otro nombre.".into()));
        }
        std::fs::write(&out, crate::subtitles::to_srt(&cues))?;
        Ok(SubtitleExport { path: out, count: cues.len() })
    }

    // -----------------------------------------------------------------------
    // Herramientas automáticas
    // -----------------------------------------------------------------------

    /// Datos de un clip con medio para analizarlo.
    fn clip_source(&self, clip_id: Uuid) -> Result<(timeline::Clip, Uuid, MediaItem, TimeBase)> {
        self.with_session(|s| {
            let (track, clip) = s.project.timeline.find_clip(clip_id).ok_or_else(|| AstraError::UnknownId(clip_id.to_string()))?;
            let media_id = clip.media_id().ok_or_else(|| AstraError::InvalidInput("Los textos y los fondos no tienen sonido ni imagen que analizar.".into()))?;
            let item = s.project.media(media_id).ok_or_else(|| AstraError::UnknownId(media_id.to_string()))?.clone();
            if !item.path.is_file() {
                return Err(AstraError::NotFound(item.path.clone()));
            }
            Ok((clip.clone(), track.id, item, TimeBase::new(s.project.settings.frame_rate)))
        })
    }

    /// Iguala la sonoridad de los clips a `target_lufs` (−14 para redes, −16 para voz…).
    pub fn normalize_audio(&self, clip_ids: Vec<Uuid>, target_lufs: f64) -> Result<JobId> {
        self.tools()?;
        let mut sources = Vec::new();
        for id in clip_ids {
            let (clip, _, item, tb) = self.clip_source(id)?;
            if item.info.audio.is_none() {
                continue;
            }
            sources.push((clip, item, tb));
        }
        if sources.is_empty() {
            return Err(AstraError::InvalidInput("Los clips seleccionados no tienen sonido.".into()));
        }
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, "Normalizar volumen", None, move |ctx| {
            let tools = editor.tools()?;
            let mut items = Vec::new();
            let n = sources.len();
            for (i, (clip, item, tb)) in sources.iter().enumerate() {
                ctx.check()?;
                let dur = clip.source_advance(*tb, clip.duration).max(tb.frames_to_us(1));
                if let Some(lufs) = crate::analysis::loudness(tools, &item.path, clip.source_in_us, dur, &ctx.cancel)? {
                    let gain_db = (target_lufs - lufs).clamp(-30.0, 12.0);
                    let volume = 10f64.powf(gain_db / 20.0).clamp(0.0, 4.0);
                    items.push(timeline::ops::ClipVolume { clip_id: clip.id, volume });
                }
                ctx.progress(Some((i + 1) as f64 / n as f64), None);
            }
            if items.is_empty() {
                editor.notice(NoticeLevel::Info, "No hay sonido que normalizar", Some("Los clips analizados están en silencio.".into()));
                return Ok(());
            }
            let count = items.len();
            editor.timeline_edit(TimelineOp::SetClipVolumes { items, label: Some("Normalizar volumen".into()) })?;
            editor.notice(NoticeLevel::Info, format!("Volumen normalizado en {count} clip(s)"), Some(format!("Objetivo: {target_lufs} LUFS.")));
            Ok(())
        }))
    }

    /// Detecta los silencios de un clip y los quita cerrando los huecos.
    pub fn remove_silences(&self, clip_id: Uuid, threshold_db: f64, min_silence_s: f64) -> Result<JobId> {
        self.tools()?;
        let (clip, track_id, item, tb) = self.clip_source(clip_id)?;
        if item.info.audio.is_none() {
            return Err(AstraError::InvalidInput("Este clip no tiene sonido.".into()));
        }
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, format!("Quitar silencios de {}", item.name), None, move |ctx| {
            let tools = editor.tools()?;
            let dur = clip.source_advance(tb, clip.duration);
            let found = crate::analysis::silences(tools, &item.path, clip.source_in_us, dur, threshold_db, min_silence_s, &ctx.cancel)?;
            // Se deja un margen de 0,1 s a cada lado para no cortar el principio o el final de las palabras.
            let pad = 0.1;
            let ranges: Vec<(timeline::Frame, timeline::Frame)> = found
                .iter()
                .filter_map(|&(s, e)| {
                    let (s, e) = (if s <= 0.0 { 0.0 } else { s + pad }, if e >= dur as f64 / 1e6 - 0.01 { e } else { e - pad });
                    let at = |sec: f64| {
                        if clip.speed_curve.is_some() {
                            clip.start + clip.local_at_source(tb, sec * 1e6).round() as timeline::Frame
                        } else {
                            clip.start + tb.us_to_frames_round((sec * 1e6 / clip.speed) as i64)
                        }
                    };
                    let (fs, fe) = (at(s), at(e));
                    (fe - fs >= 2).then_some((fs.max(clip.start), fe.min(clip.end())))
                })
                .collect();
            if ranges.is_empty() {
                editor.notice(NoticeLevel::Info, "No se encontraron silencios", Some("Prueba con un umbral más alto (menos estricto).".into()));
                return Ok(());
            }
            if !editor.clip_unchanged(&clip, track_id) {
                return Ok(());
            }
            let total: timeline::Frame = ranges.iter().map(|(s, e)| e - s).sum();
            let n = ranges.len();
            editor.timeline_edit(TimelineOp::RemoveRanges { track_id, ranges, label: Some("Quitar silencios".into()) })?;
            let secs = tb.frames_to_us(total) as f64 / 1e6;
            editor.notice(NoticeLevel::Info, format!("Se quitaron {n} silencios ({secs:.1} s)"), Some("Puedes deshacerlo con Ctrl+Z.".into()));
            Ok(())
        }))
    }

    /// Marca el ritmo de un clip con sonido (una canción): un marcador en cada pulso (o
    /// cada `every` pulsos), para cortar a ritmo con el imán de la línea de tiempo.
    pub fn mark_beats(&self, clip_id: Uuid, every: u32) -> Result<JobId> {
        self.tools()?;
        if !matches!(every, 1 | 2 | 4 | 8) {
            return Err(AstraError::InvalidInput("Elige marcar cada 1, 2, 4 u 8 pulsos.".into()));
        }
        let (clip, track_id, item, tb) = self.clip_source(clip_id)?;
        if item.info.audio.is_none() || clip.freeze {
            return Err(AstraError::InvalidInput("Este clip no tiene sonido.".into()));
        }
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, format!("Detectar el ritmo de {}", item.name), None, move |ctx| {
            let tools = editor.tools()?;
            let dur = clip.source_advance(tb, clip.duration);
            let Some(track) = crate::analysis::beats(tools, &item.path, clip.source_in_us, dur, &ctx.cancel)? else {
                editor.notice(NoticeLevel::Info, "No se ha encontrado un ritmo claro", Some("Funciona mejor con música con percusión.".into()));
                return Ok(());
            };
            if !editor.clip_unchanged(&clip, track_id) {
                return Ok(());
            }
            let to_frame = |sec: f64| -> timeline::Frame {
                if clip.speed_curve.is_some() {
                    clip.start + clip.local_at_source(tb, sec * 1e6).round() as timeline::Frame
                } else {
                    clip.start + tb.us_to_frames_round((sec * 1e6 / clip.speed) as i64)
                }
            };
            let frames: Vec<timeline::Frame> =
                track.beats.iter().step_by(every as usize).map(|&s| to_frame(s)).filter(|f| *f >= clip.start && *f < clip.end()).collect();
            if frames.is_empty() {
                editor.notice(NoticeLevel::Info, "No se ha encontrado un ritmo claro", Some("Funciona mejor con música con percusión.".into()));
                return Ok(());
            }
            // Los puntos que ya tienen marcador (de una pasada anterior) se dejan como están.
            let taken: std::collections::HashSet<timeline::Frame> = editor.with_session(|s| Ok(s.project.timeline.markers.iter().map(|m| m.frame).collect()))?;
            let frames: Vec<timeline::Frame> = frames.into_iter().filter(|f| !taken.contains(f)).collect();
            if frames.is_empty() {
                editor.notice(NoticeLevel::Info, "El ritmo ya estaba marcado", None);
                return Ok(());
            }
            let n = frames.len();
            editor.timeline_edit(TimelineOp::AddMarkers { frames, name: Some("Ritmo".into()), color: Some("#2dd4bf".into()), label: Some("Marcar el ritmo".into()) })?;
            let bpm = track.bpm.round();
            editor.notice(NoticeLevel::Info, format!("{n} marcadores de ritmo ({bpm} pulsos por minuto)"), Some("El imán de la línea de tiempo se ajusta a ellos al cortar y mover clips.".into()));
            Ok(())
        }))
    }

    /// Baja el volumen de un clip (música) mientras suenan voces en otras pistas:
    /// analiza dónde hay voz y crea fotogramas clave de volumen, que se pueden retocar.
    pub fn duck_under_voice(&self, clip_id: Uuid, duck_db: f64) -> Result<JobId> {
        self.tools()?;
        if !(-40.0..=-1.0).contains(&duck_db) {
            return Err(AstraError::InvalidInput("La reducción debe estar entre −40 y −1 dB.".into()));
        }
        let (music, track_id, item, tb) = self.clip_source(clip_id)?;
        if item.info.audio.is_none() {
            return Err(AstraError::InvalidInput("Este clip no tiene sonido.".into()));
        }
        // Voces: lo que suena en otras pistas a la vez que este clip.
        let voices: Vec<(timeline::Clip, PathBuf)> = self.with_session(|s| {
            let linked: std::collections::HashSet<Uuid> = s.project.timeline.linked_ids(clip_id).into_iter().collect();
            let mut out = Vec::new();
            for t in &s.project.timeline.tracks {
                if t.id == track_id || t.muted {
                    continue;
                }
                for c in &t.clips {
                    if linked.contains(&c.id) || !c.enabled || c.muted || c.freeze || c.end() <= music.start || c.start >= music.end() {
                        continue;
                    }
                    let Some(m) = c.media_id().and_then(|id| s.project.media(id)) else { continue };
                    let sounds = m.info.audio.is_some() && (t.kind == timeline::TrackKind::Audio || (m.kind == MediaKind::Video && !c.audio_detached));
                    if sounds && m.path.is_file() {
                        out.push((c.clone(), m.path.clone()));
                    }
                }
            }
            Ok(out)
        })?;
        if voices.is_empty() {
            return Err(AstraError::InvalidInput("No hay voces en otras pistas que suenen a la vez que este clip.".into()));
        }
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, format!("Bajar {} con la voz", item.name), None, move |ctx| {
            let tools = editor.tools()?;
            let fps = tb.rate.as_f64();
            // Tramos con voz, en fotogramas de la línea de tiempo.
            let mut speech: Vec<(f64, f64)> = Vec::new();
            for (c, path) in &voices {
                ctx.cancel.check()?;
                let dur = c.source_advance(tb, c.duration);
                let silent = crate::analysis::silences(tools, path, c.source_in_us, dur, -35.0, 0.4, &ctx.cancel)?;
                let total = dur as f64 / 1e6;
                let mut t = 0.0;
                let to_frame = |sec: f64| if c.speed_curve.is_some() { c.start as f64 + c.local_at_source(tb, sec * 1e6) } else { c.start as f64 + sec * fps / c.speed };
                for (a, b) in silent.iter().copied().chain(std::iter::once((total, total))) {
                    if a - t > 0.05 {
                        speech.push((to_frame(t), to_frame(a)));
                    }
                    t = b;
                }
            }
            // Solo dentro del clip, ordenados y unidos si están muy cerca.
            let fade = (0.25 * fps).round();
            let (lo, hi) = (music.start as f64, music.end() as f64);
            let mut spans: Vec<(f64, f64)> = speech.into_iter().map(|(a, b)| (a.max(lo), b.min(hi))).filter(|(a, b)| b > a).collect();
            spans.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut merged: Vec<(f64, f64)> = Vec::new();
            for (a, b) in spans {
                match merged.last_mut() {
                    Some(last) if a - last.1 < 2.0 * fade + 0.6 * fps => last.1 = last.1.max(b),
                    _ => merged.push((a, b)),
                }
            }
            if merged.is_empty() {
                editor.notice(NoticeLevel::Info, "No se ha encontrado voz", Some("Las otras pistas están en silencio mientras suena este clip.".into()));
                return Ok(());
            }
            if !editor.clip_unchanged(&music, track_id) {
                return Ok(());
            }
            let base = music.volume.max(0.0);
            let ducked = base * 10f64.powf(duck_db / 20.0);
            let rel = |f: f64| (f - music.start as f64).round() as i64;
            let mut keys = Vec::new();
            for (a, b) in &merged {
                keys.push(timeline::style::Key { frame: rel(a - fade), value: base, ease: Default::default() });
                keys.push(timeline::style::Key { frame: rel(*a), value: ducked, ease: Default::default() });
                keys.push(timeline::style::Key { frame: rel(*b), value: ducked, ease: Default::default() });
                keys.push(timeline::style::Key { frame: rel(b + fade), value: base, ease: Default::default() });
            }
            let n = merged.len();
            editor.timeline_edit(TimelineOp::UpdateLook {
                clip_ids: vec![music.id],
                patch: serde_json::json!({ "keyframes": { "volume": keys } }),
                label: Some("Bajar con la voz".into()),
            })?;
            editor.notice(NoticeLevel::Info, format!("Volumen bajado en {n} tramos con voz"), Some("Son fotogramas clave de volumen: puedes retocarlos o deshacerlo con Ctrl+Z.".into()));
            Ok(())
        }))
    }

    /// `true` si el clip sigue igual que cuando empezó un análisis. Si no, avisa:
    /// aplicar unos tramos calculados para otra posición cortaría lo que no es.
    fn clip_unchanged(&self, before: &timeline::Clip, track_id: Uuid) -> bool {
        let same = self
            .clip_source(before.id)
            .is_ok_and(|(c, t, _, _)| t == track_id && c.start == before.start && c.duration == before.duration && c.source_in_us == before.source_in_us && c.speed == before.speed && c.speed_curve == before.speed_curve);
        if !same {
            self.notice(NoticeLevel::Warning, "El clip cambió durante el análisis", Some("No se ha aplicado nada. Vuelve a intentarlo sin mover ni recortar el clip.".into()));
        }
        same
    }

    /// Divide un clip de vídeo en cada cambio de plano.
    pub fn split_scenes(&self, clip_id: Uuid, threshold: f64) -> Result<JobId> {
        self.tools()?;
        let (clip, track_id, item, tb) = self.clip_source(clip_id)?;
        if item.kind != MediaKind::Video {
            return Err(AstraError::InvalidInput("Solo se pueden detectar planos en un vídeo.".into()));
        }
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, format!("Detectar planos en {}", item.name), None, move |ctx| {
            let tools = editor.tools()?;
            let dur = clip.source_advance(tb, clip.duration);
            let times = crate::analysis::scene_changes(tools, &item.path, clip.source_in_us, dur, threshold.clamp(0.05, 0.95), &ctx.cancel)?;
            let frames: Vec<timeline::Frame> = times
                .iter()
                .map(|t| {
                    if clip.speed_curve.is_some() {
                        clip.start + clip.local_at_source(tb, t * 1e6).round() as timeline::Frame
                    } else {
                        clip.start + tb.us_to_frames_round((t * 1e6 / clip.speed) as i64)
                    }
                })
                .filter(|f| *f > clip.start && *f < clip.end())
                .collect();
            if frames.is_empty() {
                editor.notice(NoticeLevel::Info, "No se encontraron cambios de plano", None);
                return Ok(());
            }
            if !editor.clip_unchanged(&clip, track_id) {
                return Ok(());
            }
            let n = frames.len();
            editor.timeline_edit(TimelineOp::SplitAt { clip_id: clip.id, frames, label: Some("Dividir por planos".into()) })?;
            editor.notice(NoticeLevel::Info, format!("Clip dividido en {} planos", n + 1), None);
            Ok(())
        }))
    }

    /// Procesa un clip en un archivo nuevo (invertirlo o quitarle el ruido) y
    /// pone ese archivo como su medio. El original no se toca; deshacer vuelve
    /// a dejar el clip como estaba.
    pub fn process_clip(&self, clip_id: Uuid, process: ClipProcess) -> Result<JobId> {
        self.tools()?;
        let (clip, _track_id, item, tb) = self.clip_source(clip_id)?;
        if clip.freeze {
            return Err(AstraError::InvalidInput("Un fotograma congelado no se puede procesar.".into()));
        }
        if item.kind == MediaKind::Image {
            return Err(AstraError::InvalidInput("Las imágenes fijas no se pueden invertir ni limpiar.".into()));
        }
        let total_us = item.info.duration.map(|d| (d * 1e6) as i64).ok_or_else(|| AstraError::InvalidInput("No se conoce la duración de este medio.".into()))?;
        // Los clips que cambian de medio, con el tipo de su pista.
        let (targets, separate) = self.with_session(|s| {
            let tl = &s.project.timeline;
            // Los vinculados con el mismo tramo del mismo medio cambian a la vez.
            let linked: Vec<(TrackKind, Uuid)> = tl
                .linked_ids(clip.id)
                .into_iter()
                .filter_map(|id| tl.find_clip(id).filter(|(_, c)| same_span(c, &clip)).map(|(t, c)| (t.kind, c.id)))
                .collect();
            let kind = tl.find_clip(clip.id).map(|(t, _)| t.kind).ok_or_else(|| AstraError::UnknownId(clip.id.to_string()))?;
            let chosen = match process {
                ClipProcess::Reverse => (linked, false),
                ClipProcess::Denoise { .. } => {
                    if item.info.audio.is_none() {
                        return Err(AstraError::InvalidInput("Este clip no tiene sonido.".into()));
                    }
                    match kind {
                        TrackKind::Audio => (vec![(kind, clip.id)], false),
                        // El sonido de un vídeo se separa para sustituirlo por el limpio.
                        TrackKind::Video if !clip.audio_detached => (vec![], true),
                        TrackKind::Video => {
                            let audio: Vec<(TrackKind, Uuid)> = linked.into_iter().filter(|(k, _)| *k == TrackKind::Audio).collect();
                            if audio.is_empty() {
                                return Err(AstraError::InvalidInput("El sonido de este vídeo está separado: limpia el clip de sonido.".into()));
                            }
                            (audio, false)
                        }
                    }
                }
            };
            for (_, id) in chosen.0.iter().chain(std::iter::once(&(kind, clip.id))) {
                if tl.find_clip(*id).is_some_and(|(t, _)| t.locked) {
                    return Err(AstraError::InvalidInput("La pista está bloqueada: desbloquéala para procesar el clip.".into()));
                }
            }
            Ok(chosen)
        })?;
        // Se procesa también un poco antes y después (hasta 2 s) para poder alargar el clip.
        let adv = clip.source_advance(tb, clip.duration);
        let pre = clip.source_in_us.clamp(0, PROCESS_HANDLE_US);
        let post = (total_us - (clip.source_in_us + adv)).clamp(0, PROCESS_HANDLE_US);
        let reverse = matches!(process, ClipProcess::Reverse);
        // Solo hace falta la imagen si algún clip que cambia está en una pista de vídeo.
        let has_video = reverse && item.kind == MediaKind::Video && targets.iter().any(|(k, _)| *k == TrackKind::Video);
        let has_audio = item.info.audio.is_some();
        let targets: Vec<Uuid> = targets.into_iter().map(|(_, id)| id).collect();
        let dest = self.processed_path(&item, process, has_video)?;
        let (verb, label) = match process {
            ClipProcess::Reverse => ("Invirtiendo", "Invertir clip"),
            ClipProcess::Denoise { .. } => ("Limpiando el sonido de", "Reducir ruido"),
        };
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Analyze, format!("{verb} {}", item.name), None, move |ctx| {
            let result = (|| -> Result<Uuid> {
                let tools = editor.tools()?;
                let vi = item.info.video.as_ref();
                // Frecuencia de la imagen: con frecuencia variable, la nominal (se pasa a constante).
                let fps = vi
                    .and_then(|v| if v.variable_frame_rate { v.nominal_frame_rate.or(v.frame_rate) } else { v.frame_rate.or(v.nominal_frame_rate) })
                    .map_or(30.0, |r| r.as_f64())
                    .clamp(1.0, 120.0);
                let span = process::Span {
                    path: &item.path,
                    start_us: clip.source_in_us - pre,
                    dur_us: adv + pre + post,
                    has_video,
                    has_audio,
                    fps,
                    variable_frame_rate: vi.is_some_and(|v| v.variable_frame_rate),
                    size: vi.map_or((1920, 1080), |v| v.display_size()),
                    audio_chunk_us: process::AUDIO_CHUNK_US,
                };
                match process {
                    ClipProcess::Reverse => process::reverse(tools, &span, &dest, &ctx.cancel, |f| ctx.progress(Some(f * 0.95), None))?,
                    ClipProcess::Denoise { strength } => process::denoise(tools, &span, strength, &dest, &ctx.cancel, |f| ctx.progress(Some(f * 0.95), None))?,
                }
                let probed = probe::probe(tools, &dest, &ctx.cancel)?;
                let new_total = probed.info.duration.map_or(0, |d| (d * 1e6) as i64);
                // Al invertir, lo que iba después del clip queda delante.
                let wanted_in = if reverse { post } else { pre };
                let source_in_us = wanted_in.min(new_total - adv).max(0);
                let new_item = MediaItem {
                    id: Uuid::new_v4(),
                    name: display_name(&dest),
                    path: dest.clone(),
                    relative_path: None,
                    kind: probed.kind,
                    fingerprint: Fingerprint::compute(&dest)?,
                    info: probed.info,
                    bin_id: item.bin_id,
                    favorite: false,
                    imported_at: Utc::now(),
                };
                let new_id = new_item.id;
                let cache = editor.0.cache.clone();
                let rev = editor.with_session(|s| {
                    s.mutate(label, None, |p| {
                        // Todo en la misma comprobación que el cambio: si algún clip se ha
                        // movido, recortado o borrado mientras tanto, no se aplica nada.
                        let unchanged = std::iter::once(&clip.id).chain(targets.iter()).all(|id| p.timeline.find_clip(*id).is_some_and(|(_, c)| same_span(c, &clip)));
                        if !unchanged {
                            return Err(AstraError::InvalidInput("El clip cambió mientras se procesaba; no se ha aplicado nada. Vuelve a intentarlo sin moverlo ni recortarlo.".into()));
                        }
                        // En la misma carpeta que el original (si sigue existiendo).
                        let bin_id = new_item.bin_id.filter(|b| p.bin(*b).is_some());
                        p.media.push(MediaItem { bin_id, ..new_item.clone() });
                        let media = timeline::media_lookup(&p.media);
                        let octx = timeline::ops::Ctx { media: &media, tb: TimeBase::new(p.settings.frame_rate) };
                        let mut targets = targets.clone();
                        if separate {
                            let out = timeline::ops::apply(&mut p.timeline, TimelineOp::SeparateAudio { clip_ids: vec![clip.id] }, &octx)?;
                            targets = out.selection;
                        }
                        let items = targets.iter().map(|id| timeline::ops::SourceSwap { clip_id: *id, media_id: new_id, source_in_us }).collect();
                        timeline::ops::apply(&mut p.timeline, TimelineOp::ReplaceSource { items, label: Some(label.into()) }, &octx)?;
                        Ok(())
                    })?;
                    s.refresh_media_runtime(new_id, &cache);
                    Ok(s.revision())
                })?;
                editor.emit_changed(rev);
                Ok(new_id)
            })();
            match result {
                Ok(new_id) => {
                    editor.schedule_assets(new_id);
                    ctx.progress(Some(1.0), None);
                    Ok(())
                }
                Err(e) => {
                    // Lo que no llega al proyecto no se deja en el disco.
                    let _ = std::fs::remove_file(&dest);
                    if let Some(dir) = dest.parent() {
                        let _ = std::fs::remove_dir(dir); // solo si quedó vacía
                    }
                    Err(e)
                }
            }
        }))
    }

    /// Dónde se guarda un medio procesado: junto al proyecto si ya está guardado
    /// (en «<proyecto> - medios procesados») y, si no, en los datos de la aplicación.
    /// El nombre se reserva creando el archivo vacío en el acto, así que dos
    /// trabajos a la vez nunca eligen el mismo ni se sustituye nada que existiera.
    fn processed_path(&self, item: &MediaItem, process: ClipProcess, has_video: bool) -> Result<PathBuf> {
        let dir = self.with_session(|s| {
            Ok(match &s.path {
                Some(p) => {
                    let stem = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Proyecto".into());
                    p.parent().unwrap_or(Path::new(".")).join(format!("{stem} - medios procesados"))
                }
                None => self.0.paths.data_dir.join("medios procesados").join(s.project.id.to_string()),
            })
        })?;
        std::fs::create_dir_all(&dir)?;
        let stem = item.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "clip".into());
        let tag = match process {
            ClipProcess::Reverse => "invertido",
            ClipProcess::Denoise { .. } => "sin ruido",
        };
        let ext = process::output_extension(has_video);
        for n in 1..1000 {
            let name = if n == 1 { format!("{stem} ({tag}).{ext}") } else { format!("{stem} ({tag} {n}).{ext}") };
            let path = dir.join(name);
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(AstraError::InvalidInput("Hay demasiados archivos procesados de este medio.".into()))
    }

    // -----------------------------------------------------------------------
    // Textos
    // -----------------------------------------------------------------------

    /// Imagen PNG de un texto para la vista previa, rasterizada igual que en la
    /// exportación. Se guarda en la caché (por contenido) y se reutiliza.
    pub fn text_preview(&self, text: &TextSpec, frame_height: u32) -> Result<TextPreview> {
        let frame_height = frame_height.clamp(16, 4320);
        let key = {
            use xxhash_rust::xxh3::xxh3_64;
            // La aparición no cambia la imagen: no forma parte de la clave.
            let still = TextSpec { reveal: Default::default(), ..text.clone() };
            let json = serde_json::to_vec(&still).map_err(|e| AstraError::InvalidInput(e.to_string()))?;
            format!("v2-{:016x}-{frame_height}", xxh3_64(&json))
        };
        let dir = self.0.cache.texts();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{key}.png"));
        let meta = dir.join(format!("{key}.json"));
        if let (Ok(bytes), true) = (std::fs::read(&meta), path.is_file()) {
            if let Ok(p) = serde_json::from_slice::<TextPreview>(&bytes) {
                return Ok(p);
            }
        }
        let img = render::text::render_text(text, frame_height);
        std::fs::write(&path, render::text::encode_png(&img))?;
        let preview = TextPreview { path, width: img.width, height: img.height, frame_height, units: img.units };
        let _ = std::fs::write(&meta, serde_json::to_vec(&preview).unwrap_or_default());
        Ok(preview)
    }

    /// Guarda el fotograma `frame` de la línea de tiempo como PNG (a la resolución
    /// del proyecto, tal y como saldría en la exportación).
    pub fn capture_frame(&self, frame: timeline::Frame, path: &Path) -> Result<PathBuf> {
        let tools = self.tools()?;
        let project = self.with_session(|s| Ok(s.project.clone()))?;
        let out = render::normalized_png(path);
        if project.media.iter().any(|m| render::same_file(&m.path, &out)) {
            return Err(AstraError::InvalidInput("Astra nunca sobrescribe los originales: elige otro nombre.".into()));
        }
        let range = render::plan::FrameRange { start: frame.max(0), end: frame.max(0) + 1 };
        let plan = render::plan::build_plan(&project, Some(range), |m| m.path.is_file())?;
        let s = &project.settings;
        let rgba = render::pipeline::render_still(tools, &plan, (s.width, s.height), s.frame_rate, &CancelToken::new())?;
        let png = render::text::encode_png(&render::text::RenderedText { units: Vec::new(), width: s.width, height: s.height, rgba });
        let tmp = out.with_extension("png.astra-parcial");
        std::fs::write(&tmp, png)?;
        std::fs::rename(&tmp, &out)?;
        Ok(out)
    }

    // -----------------------------------------------------------------------
    // LUT 3D
    // -----------------------------------------------------------------------

    /// Añade una LUT (`.cube`) al proyecto, tras comprobar que se puede leer.
    /// Si ya estaba (el mismo archivo), devuelve la existente.
    pub fn import_lut(&self, path: &Path) -> Result<(Uuid, ProjectSnapshot)> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        render::lut::Lut3d::load(&path)?;
        let fingerprint = Fingerprint::compute(&path)?;
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "LUT".into());
        let (id, snapshot) = self.with_session(|s| {
            if let Some(l) = s.project.luts.iter().find(|l| l.fingerprint == fingerprint || same_file(&l.path, &path)) {
                return Ok((l.id, s.snapshot()));
            }
            let id = Uuid::new_v4();
            s.mutate("Importar LUT", None, |p| {
                p.luts.push(crate::project::LutItem { id, name: name.clone(), path: path.clone(), relative_path: None, fingerprint: fingerprint.clone() });
                Ok(())
            })?;
            Ok((id, s.snapshot()))
        })?;
        self.emit_changed(snapshot.revision);
        Ok((id, snapshot))
    }

    /// Tabla de una LUT del proyecto, para la vista previa (la misma que usa la exportación).
    pub fn lut_table(&self, id: Uuid) -> Result<render::lut::Lut3d> {
        let path = self.with_session(|s| s.project.luts.iter().find(|l| l.id == id).map(|l| l.path.clone()).ok_or_else(|| AstraError::UnknownId(id.to_string())))?;
        render::lut::Lut3d::load(&path)
    }

    /// Indica dónde está ahora el archivo de una LUT (si se movió o se perdió).
    pub fn relink_lut(&self, id: Uuid, path: &Path) -> Result<ProjectSnapshot> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        render::lut::Lut3d::load(&path)?;
        let fingerprint = Fingerprint::compute(&path)?;
        Ok(self
            .edit("Localizar LUT", |p| {
                let l = p.luts.iter_mut().find(|l| l.id == id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
                l.path = path.clone();
                l.relative_path = None;
                l.fingerprint = fingerprint.clone();
                Ok(())
            })?
            .1)
    }

    /// Quita una LUT del proyecto (y de los clips que la usan), en un paso de deshacer.
    pub fn remove_lut(&self, id: Uuid) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Quitar LUT", |p| {
                let before = p.luts.len();
                p.luts.retain(|l| l.id != id);
                if p.luts.len() == before {
                    return Err(AstraError::UnknownId(id.to_string()));
                }
                for t in &mut p.timeline.tracks {
                    for c in &mut t.clips {
                        if c.look.lut.as_ref().is_some_and(|l| l.id == id) {
                            c.look.lut = None;
                        }
                    }
                }
                Ok(())
            })?
            .1)
    }

    // -----------------------------------------------------------------------
    // Exportación
    // -----------------------------------------------------------------------

    /// Formatos y codificadores disponibles en este equipo (espera a la detección).
    pub fn export_options(&self) -> Result<Vec<ExportOption>> {
        self.tools()?;
        let catalog = self.wait_for_encoders(&CancelToken::new())?;
        Ok(render::presets::export_options(&catalog))
    }

    fn prepare_export(&self, settings: &ExportSettings) -> Result<(render::pipeline::ExportSpec, ExportCheck)> {
        self.tools()?;
        let catalog = self.wait_for_encoders(&CancelToken::new())?;
        let project = self.with_session(|s| Ok(s.project.clone()))?;
        let work = self.0.paths.cache_dir.join("export-tmp").join(Uuid::new_v4().to_string());
        render::prepare(&project, settings, &catalog, work, |m| m.path.is_file())
    }

    /// Comprueba unos ajustes sin exportar: duración, tamaño estimado, espacio libre y errores.
    pub fn export_check(&self, settings: &ExportSettings) -> Result<ExportCheck> {
        Ok(self.prepare_export(settings)?.1)
    }

    /// Lanza la exportación en segundo plano (las exportaciones se encolan de una en una).
    /// Exporta el proyecto tal y como está ahora: se puede seguir editando mientras tanto.
    pub fn export(&self, settings: ExportSettings) -> Result<ExportStarted> {
        let (spec, check) = self.prepare_export(&settings)?;
        if let Some(e) = check.error {
            return Err(AstraError::InvalidInput(e));
        }
        let editor = self.clone();
        let name = spec.output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let path = spec.output.clone();
        let job = self.0.jobs.spawn(JobKind::Export, format!("Exportar «{name}»"), None, move |ctx| {
            let report = render::pipeline::run_export(editor.tools()?, &spec, &ctx.cancel, &|f, msg| ctx.progress(Some(f), msg))?;
            log::info!(
                "Exportado {} ({} fotogramas, {} bytes) en {:.1} s",
                report.path.display(),
                report.frames,
                report.bytes,
                report.seconds
            );
            Ok(())
        });
        Ok(ExportStarted { job_id: job, path })
    }

    // -----------------------------------------------------------------------
    // Biblioteca: medios
    // -----------------------------------------------------------------------

    pub fn rename_media(&self, id: Uuid, name: &str) -> Result<ProjectSnapshot> {
        let name = non_empty(name, "El nombre no puede estar vacío.")?;
        Ok(self
            .edit("Renombrar medio", |p| {
                p.media_mut(id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?.name = name;
                Ok(())
            })?
            .1)
    }

    pub fn set_favorite(&self, ids: &[Uuid], favorite: bool) -> Result<ProjectSnapshot> {
        let label = if favorite { "Marcar como favorito" } else { "Quitar de favoritos" };
        Ok(self
            .edit(label, |p| {
                for id in ids {
                    p.media_mut(*id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?.favorite = favorite;
                }
                Ok(())
            })?
            .1)
    }

    pub fn move_media_to_bin(&self, ids: &[Uuid], bin_id: Option<Uuid>) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Mover a carpeta", |p| {
                if let Some(b) = bin_id {
                    p.bin(b).ok_or_else(|| AstraError::UnknownId(b.to_string()))?;
                }
                for id in ids {
                    p.media_mut(*id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?.bin_id = bin_id;
                }
                Ok(())
            })?
            .1)
    }

    /// Quita medios de la biblioteca (el archivo original no se toca).
    pub fn remove_media(&self, ids: &[Uuid]) -> Result<ProjectSnapshot> {
        for id in ids {
            self.0.jobs.cancel_for_media(*id);
        }
        let label = if ids.len() == 1 { "Quitar medio" } else { "Quitar medios" };
        Ok(self
            .edit(label, |p| {
                let before = p.media.len();
                p.media.retain(|m| !ids.contains(&m.id));
                if p.media.len() == before {
                    return Err(AstraError::UnknownId("medios".into()));
                }
                for c in &mut p.collections {
                    c.media_ids.retain(|m| !ids.contains(m));
                }
                // Sus clips salen también de la línea de tiempo.
                for t in &mut p.timeline.tracks {
                    t.clips.retain(|c| c.media_id().is_none_or(|m| !ids.contains(&m)));
                }
                p.timeline.normalize();
                Ok(())
            })?
            .1)
    }

    // -----------------------------------------------------------------------
    // Biblioteca: carpetas y colecciones
    // -----------------------------------------------------------------------

    pub fn create_bin(&self, name: &str, parent_id: Option<Uuid>) -> Result<(Uuid, ProjectSnapshot)> {
        let name = non_empty(name, "El nombre de la carpeta no puede estar vacío.")?;
        self.edit("Nueva carpeta", |p| {
            if let Some(parent) = parent_id {
                p.bin(parent).ok_or_else(|| AstraError::UnknownId(parent.to_string()))?;
            }
            let id = Uuid::new_v4();
            p.bins.push(Bin { id, name, parent_id });
            Ok(id)
        })
    }

    pub fn rename_bin(&self, id: Uuid, name: &str) -> Result<ProjectSnapshot> {
        let name = non_empty(name, "El nombre de la carpeta no puede estar vacío.")?;
        Ok(self
            .edit("Renombrar carpeta", |p| {
                p.bins
                    .iter_mut()
                    .find(|b| b.id == id)
                    .ok_or_else(|| AstraError::UnknownId(id.to_string()))?
                    .name = name;
                Ok(())
            })?
            .1)
    }

    pub fn move_bin(&self, id: Uuid, new_parent: Option<Uuid>) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Mover carpeta", |p| {
                p.bin(id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
                if let Some(parent) = new_parent {
                    p.bin(parent).ok_or_else(|| AstraError::UnknownId(parent.to_string()))?;
                    if p.bin_is_within(parent, id) {
                        return Err(AstraError::InvalidInput("No se puede mover una carpeta dentro de sí misma.".into()));
                    }
                }
                p.bins.iter_mut().find(|b| b.id == id).expect("comprobada").parent_id = new_parent;
                Ok(())
            })?
            .1)
    }

    /// Elimina una carpeta; su contenido (medios y subcarpetas) pasa a la carpeta superior.
    pub fn delete_bin(&self, id: Uuid) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Eliminar carpeta", |p| {
                let parent = p.bin(id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?.parent_id;
                for b in &mut p.bins {
                    if b.parent_id == Some(id) {
                        b.parent_id = parent;
                    }
                }
                for m in &mut p.media {
                    if m.bin_id == Some(id) {
                        m.bin_id = parent;
                    }
                }
                p.bins.retain(|b| b.id != id);
                Ok(())
            })?
            .1)
    }

    pub fn create_collection(&self, name: &str, media_ids: &[Uuid]) -> Result<(Uuid, ProjectSnapshot)> {
        let name = non_empty(name, "El nombre de la colección no puede estar vacío.")?;
        self.edit("Nueva colección", |p| {
            let valid: Vec<Uuid> = media_ids.iter().copied().filter(|id| p.media(*id).is_some()).collect();
            let id = Uuid::new_v4();
            p.collections.push(Collection { id, name, media_ids: valid });
            Ok(id)
        })
    }

    pub fn rename_collection(&self, id: Uuid, name: &str) -> Result<ProjectSnapshot> {
        let name = non_empty(name, "El nombre de la colección no puede estar vacío.")?;
        Ok(self
            .edit("Renombrar colección", |p| {
                collection_mut(p, id)?.name = name;
                Ok(())
            })?
            .1)
    }

    pub fn delete_collection(&self, id: Uuid) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Eliminar colección", |p| {
                collection_mut(p, id)?;
                p.collections.retain(|c| c.id != id);
                Ok(())
            })?
            .1)
    }

    pub fn add_to_collection(&self, id: Uuid, media_ids: &[Uuid]) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Añadir a colección", |p| {
                let valid: Vec<Uuid> = media_ids.iter().copied().filter(|m| p.media(*m).is_some()).collect();
                let c = collection_mut(p, id)?;
                for m in valid {
                    if !c.media_ids.contains(&m) {
                        c.media_ids.push(m);
                    }
                }
                Ok(())
            })?
            .1)
    }

    pub fn remove_from_collection(&self, id: Uuid, media_ids: &[Uuid]) -> Result<ProjectSnapshot> {
        Ok(self
            .edit("Quitar de colección", |p| {
                collection_mut(p, id)?.media_ids.retain(|m| !media_ids.contains(m));
                Ok(())
            })?
            .1)
    }

    // -----------------------------------------------------------------------
    // Medios ausentes
    // -----------------------------------------------------------------------

    /// Reubica un medio en una ruta nueva. Si el archivo no coincide con el
    /// original, falla con `FingerprintMismatch` salvo que `force` sea verdadero
    /// (en cuyo caso se vuelve a analizar el archivo nuevo).
    pub fn relink_media(&self, id: Uuid, new_path: &Path, force: bool) -> Result<ProjectSnapshot> {
        if !new_path.is_file() {
            return Err(AstraError::NotFound(new_path.to_path_buf()));
        }
        let current = self
            .with_session(|s| Ok(s.project.media(id).cloned()))?
            .ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
        let fingerprint = Fingerprint::compute(new_path)?;
        let replacement = if fingerprint == current.fingerprint {
            None
        } else if force {
            Some(probe::probe(self.tools()?, new_path, &CancelToken::new())?)
        } else {
            return Err(AstraError::FingerprintMismatch);
        };
        let new_path = new_path.to_path_buf();
        let (_, snapshot) = self.edit("Reubicar medio", move |p| {
            let m = p.media_mut(id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
            m.path = new_path;
            m.relative_path = None;
            if let Some(probed) = replacement {
                m.fingerprint = fingerprint;
                m.kind = probed.kind;
                m.info = probed.info;
                // Un archivo distinto puede ser más corto: los clips se ajustan a lo que hay.
                let media = timeline::media_lookup(&p.media);
                let tb = TimeBase::new(p.settings.frame_rate);
                if let Some(total) = media.get(&id).and_then(|l| l.duration_us) {
                    for c in p.timeline.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
                        if c.media_id() != Some(id) || c.freeze {
                            continue;
                        }
                        let left = total - c.source_in_us;
                        if left <= 0 {
                            return Err(AstraError::InvalidInput("El archivo nuevo es más corto que el tramo que usa la línea de tiempo.".into()));
                        }
                        if c.speed_curve.is_some() {
                            // Con curva se recorta conservando lo que ya se veía en cada fotograma.
                            let max = (c.local_at_source(tb, left as f64).floor() as timeline::Frame).max(1);
                            if max < c.duration {
                                c.reshape(tb, 0, max);
                            }
                            continue;
                        }
                        let max = tb.us_to_frames_floor((left as f64 / c.speed).floor() as i64).max(1);
                        c.duration = c.duration.min(max);
                    }
                }
                // Si no encaja (p. ej. un audio donde había un vídeo), se rechaza sin tocar nada.
                p.timeline
                    .validate(&media, tb)
                    .map_err(|e| AstraError::InvalidInput(format!("El archivo nuevo no encaja en la línea de tiempo: {e}")))?;
            }
            Ok(())
        })?;
        self.refresh_runtime_of(id);
        self.schedule_assets(id);
        self.snapshot().or(Ok(snapshot))
    }

    fn refresh_runtime_of(&self, id: Uuid) {
        let cache = self.0.cache.clone();
        if let Ok(rev) = self.with_session(|s| {
            s.refresh_media_runtime(id, &cache);
            s.touch();
            Ok(s.revision())
        }) {
            self.emit_changed(rev);
        }
    }

    /// Busca en una carpeta todos los medios ausentes y los reubica (trabajo en segundo plano).
    pub fn search_missing_in_folder(&self, folder: PathBuf) -> Result<JobId> {
        if !folder.is_dir() {
            return Err(AstraError::NotFound(folder));
        }
        let missing: Vec<MediaItem> = self.with_session(|s| {
            Ok(s.project
                .media
                .iter()
                .filter(|m| s.runtime.get(&m.id).is_some_and(|r| !r.online))
                .cloned()
                .collect())
        })?;
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Relink, "Buscando medios ausentes", None, move |ctx| {
            ctx.progress(None, Some(folder.display().to_string()));
            let refs: Vec<&MediaItem> = missing.iter().collect();
            let found = relink::search_folder(&refs, &folder, &ctx.cancel)?;
            if !found.is_empty() {
                let cache = editor.0.cache.clone();
                let rev = editor.with_session(|s| {
                    s.mutate("Reubicar medios", None, |p| {
                        for (id, path) in &found {
                            if let Some(m) = p.media_mut(*id) {
                                m.path = path.clone();
                                m.relative_path = None;
                            }
                        }
                        Ok(())
                    })?;
                    s.refresh_runtime(&cache);
                    Ok(s.revision())
                })?;
                editor.emit_changed(rev);
                for id in found.keys() {
                    editor.schedule_assets(*id);
                }
            }
            let still = missing.len() - found.len();
            let level = if still == 0 { NoticeLevel::Info } else { NoticeLevel::Warning };
            editor.notice(
                level,
                format!("Se reubicaron {} de {} medios ausentes", found.len(), missing.len()),
                (still > 0).then(|| format!("Siguen sin encontrarse {still}.")),
            );
            Ok(())
        }))
    }

    // -----------------------------------------------------------------------
    // Recopilar medios
    // -----------------------------------------------------------------------

    /// Copia los medios originales a una carpeta junto al proyecto y actualiza
    /// las rutas. Los originales no se mueven ni se borran.
    pub fn collect_media(&self, dest: Option<PathBuf>) -> Result<JobId> {
        let (project_path, project_name, items) = self.with_session(|s| {
            let path = s.path.clone().ok_or(AstraError::ProjectNotSaved)?;
            let online: Vec<MediaItem> = s
                .project
                .media
                .iter()
                .filter(|m| s.runtime.get(&m.id).is_some_and(|r| r.online))
                .cloned()
                .collect();
            let luts: Vec<crate::project::LutItem> = s.project.luts.iter().filter(|l| l.path.is_file()).cloned().collect();
            Ok((path, s.project.name.clone(), (online, luts)))
        })?;
        let dest = dest.unwrap_or_else(|| {
            project_path
                .parent()
                .unwrap_or(Path::new("."))
                .join(format!("{} - Medios", sanitize_file_name(&project_name)))
        });
        let editor = self.clone();
        Ok(self.0.jobs.spawn(JobKind::Collect, "Recopilando medios", None, move |ctx| editor.run_collect(ctx, &dest, items)))
    }

    fn run_collect(&self, ctx: &crate::jobs::JobContext, dest: &Path, (items, luts): (Vec<MediaItem>, Vec<crate::project::LutItem>)) -> Result<()> {
        std::fs::create_dir_all(dest)?;
        let to_copy: Vec<&MediaItem> = items.iter().filter(|m| !m.path.starts_with(dest)).collect();
        let needed: u64 = to_copy.iter().map(|m| m.fingerprint.size).sum();
        if let Ok(available) = fs4::available_space(dest) {
            // Margen del 2 % para no dejar el disco completamente lleno.
            if needed + needed / 50 > available {
                return Err(AstraError::InsufficientSpace { needed, available });
            }
        }

        let mut copied_bytes = 0u64;
        let mut new_paths: Vec<(Uuid, PathBuf)> = Vec::new();
        for item in to_copy {
            ctx.check()?;
            ctx.progress(Some(progress_of(copied_bytes, needed)), Some(item.name.clone()));
            let target = unique_target(dest, &item.path, &item.fingerprint)?;
            if !target.exists() {
                let temp = target.with_file_name(format!(
                    ".{}.part",
                    target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                ));
                let base = copied_bytes;
                let res = copy_with_progress(&item.path, &temp, &ctx.cancel, |n| {
                    ctx.progress(Some(progress_of(base + n, needed)), None);
                });
                if let Err(e) = res {
                    let _ = std::fs::remove_file(&temp);
                    return Err(e);
                }
                if std::fs::metadata(&temp)?.len() != item.fingerprint.size {
                    let _ = std::fs::remove_file(&temp);
                    return Err(AstraError::InvalidInput(format!("La copia de «{}» no está completa.", item.name)));
                }
                std::fs::rename(&temp, &target)?;
            }
            copied_bytes += item.fingerprint.size;
            new_paths.push((item.id, target));
        }
        // Las LUT también van con el proyecto (son archivos pequeños).
        let mut lut_paths: Vec<(Uuid, PathBuf)> = Vec::new();
        for l in luts.iter().filter(|l| !l.path.starts_with(dest)) {
            ctx.check()?;
            let target = unique_target(dest, &l.path, &l.fingerprint)?;
            if !target.exists() {
                let temp = target.with_file_name(format!(".{}.part", target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
                if let Err(e) = std::fs::copy(&l.path, &temp).and_then(|_| std::fs::rename(&temp, &target)) {
                    let _ = std::fs::remove_file(&temp);
                    return Err(e.into());
                }
            }
            lut_paths.push((l.id, target));
        }

        let cache = self.0.cache.clone();
        let rev = self.with_session(|s| {
            s.mutate("Recopilar medios", None, |p| {
                for (id, path) in &new_paths {
                    if let Some(m) = p.media_mut(*id) {
                        m.path = path.clone();
                        m.relative_path = None;
                    }
                }
                for (id, path) in &lut_paths {
                    if let Some(l) = p.luts.iter_mut().find(|l| l.id == *id) {
                        l.path = path.clone();
                        l.relative_path = None;
                    }
                }
                Ok(())
            })?;
            s.refresh_runtime(&cache);
            Ok(s.revision())
        })?;
        self.emit_changed(rev);
        self.notice(
            NoticeLevel::Info,
            format!("{} medios copiados a la carpeta del proyecto", new_paths.len()),
            Some(dest.display().to_string()),
        );
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Funciones auxiliares
// ---------------------------------------------------------------------------

/// Borra los restos de exportaciones interrumpidas (cierre inesperado). Solo los antiguos:
/// otra ventana de Astra puede estar exportando ahora mismo.
fn remove_old_export_leftovers(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(2 * 24 * 3600)));
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn collection_mut(p: &mut Project, id: Uuid) -> Result<&mut Collection> {
    p.collections
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| AstraError::UnknownId(id.to_string()))
}

fn non_empty(s: &str, message: &str) -> Result<String> {
    let t = s.trim();
    if t.is_empty() {
        Err(AstraError::InvalidInput(message.into()))
    } else {
        Ok(t.chars().take(200).collect())
    }
}

/// El clip sigue usando el mismo tramo del mismo medio que `before`.
fn same_span(c: &timeline::Clip, before: &timeline::Clip) -> bool {
    c.media_id() == before.media_id() && c.source_in_us == before.source_in_us && c.duration == before.duration && c.speed == before.speed && c.speed_curve == before.speed_curve && !c.freeze
}

fn display_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn summarize(items: &[String]) -> String {
    let mut s = items.iter().take(5).cloned().collect::<Vec<_>>().join("\n");
    if items.len() > 5 {
        s.push_str(&format!("\n… y {} más", items.len() - 5));
    }
    s
}

fn same_file(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

fn progress_of(done: u64, total: u64) -> f64 {
    if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    }
}

/// Actualiza metadatos y rutas relativas antes de escribir en disco.
fn prepare_for_save(project: &mut Project, project_dir: &Path) {
    project.modified_at = Utc::now();
    project.app_version = crate::APP_VERSION.to_string();
    for m in &mut project.media {
        m.relative_path = relative_to(&m.path, project_dir);
    }
    for l in &mut project.luts {
        l.relative_path = relative_to(&l.path, project_dir);
    }
}

/// Ruta de `path` relativa a `base`, si comparten unidad o raíz.
pub fn relative_to(path: &Path, base: &Path) -> Option<PathBuf> {
    let p: Vec<Component> = path.components().collect();
    let b: Vec<Component> = base.components().collect();
    if p.is_empty() || b.is_empty() || p.first() != b.first() {
        return None;
    }
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c.as_os_str());
    }
    Some(out)
}

fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').to_string();
    if trimmed.is_empty() {
        "Proyecto".into()
    } else {
        trimmed
    }
}

/// Destino dentro de `dest` para copiar `src`. Si ya existe un archivo con el
/// mismo nombre y el mismo contenido, se reutiliza; si es distinto, se numera.
fn unique_target(dest: &Path, src: &Path, fp: &Fingerprint) -> Result<PathBuf> {
    let file_name = src
        .file_name()
        .ok_or_else(|| AstraError::InvalidInput("ruta sin nombre de archivo".into()))?;
    let candidate = dest.join(file_name);
    if !candidate.exists() || Fingerprint::compute(&candidate).ok().as_ref() == Some(fp) {
        return Ok(candidate);
    }
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 2..10_000 {
        let c = dest.join(format!("{stem} ({n}){ext}"));
        if !c.exists() || Fingerprint::compute(&c).ok().as_ref() == Some(fp) {
            return Ok(c);
        }
    }
    Err(AstraError::InvalidInput("demasiados archivos con el mismo nombre".into()))
}

fn copy_with_progress(src: &Path, dst: &Path, cancel: &CancelToken, mut on_bytes: impl FnMut(u64)) -> Result<()> {
    use std::io::{Read, Write};
    let mut input = std::fs::File::open(src)?;
    let mut output = std::fs::File::create(dst)?;
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let mut total = 0u64;
    loop {
        cancel.check()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        total += n as u64;
        on_bytes(total);
    }
    output.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths() {
        let base = Path::new("/home/u/Proyectos/Viaje");
        assert_eq!(relative_to(Path::new("/home/u/Proyectos/Viaje/media/a.mp4"), base), Some(PathBuf::from("media/a.mp4")));
        assert_eq!(relative_to(Path::new("/home/u/Vídeos/b.mp4"), base), Some(PathBuf::from("../../Vídeos/b.mp4")));
        assert_eq!(relative_to(Path::new("relativo/b.mp4"), base), None);
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(sanitize_file_name("Mi: viaje?"), "Mi_ viaje_");
        assert_eq!(sanitize_file_name("  ...  "), "Proyecto");
    }
}
