//! Actualizaciones, como las de ASTRA: el editor pregunta a GitHub cuál es la última versión
//! publicada en su propio repositorio, descarga su instalador de fondo, lo comprueba
//! (`release.rs`) y se lo deja instalar en el primer momento tranquilo (`quiet.rs`) o cuando la
//! persona lo pide. El editor se cierra, el instalador lo vuelve a abrir en la versión nueva y
//! aparece el proyecto que estaba abierto.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::release::{self, Update};
use crate::{quiet, AppState};

const REPO: &str = "jgr-ry/Astra-Video-Editor";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("Astra-Video-Editor/", env!("CARGO_PKG_VERSION"));

const EVENT_AVAILABLE: &str = "astra://update-available";
const EVENT_PROGRESS: &str = "astra://update-progress";

/// Carpeta de datos de la aplicación; se fija al arrancar.
static DATA: OnceLock<PathBuf> = OnceLock::new();
/// Versión a la que se acaba de actualizar, para contarlo una vez.
static UPDATED_TO: Mutex<Option<String>> = Mutex::new(None);
static FOUND: Mutex<Option<Update>> = Mutex::new(None);
/// Descargada y comprobada, a la espera de un momento tranquilo.
static READY: Mutex<Option<(Update, PathBuf)>> = Mutex::new(None);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static INSTALLING: AtomicBool = AtomicBool::new(false);
/// La ventana tiene algo a medias que se perdería al reiniciar. Hasta que diga lo contrario, sí.
static HOLD: AtomicBool = AtomicBool::new(true);

fn data(name: &str) -> PathBuf {
    DATA.get().cloned().unwrap_or_else(std::env::temp_dir).join(name)
}

fn folder() -> PathBuf {
    data("updates")
}

fn tried_note() -> PathBuf {
    data("update-tried.txt")
}

/// Lo que hay que recordar mientras el instalador trabaja.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Handover {
    version: String,
    /// Proyecto que estaba abierto.
    project: Option<PathBuf>,
}

fn handover_note() -> PathBuf {
    data("update-handover.json")
}

/// Se llama al arrancar. Devuelve el proyecto que estaba abierto si esto es la vuelta de una
/// actualización.
pub fn arrived(data_dir: &Path) -> Option<PathBuf> {
    let _ = DATA.set(data_dir.to_path_buf());
    let (project, updated) = take_handover(&handover_note(), CURRENT);
    *UPDATED_TO.lock() = updated;
    project
}

/// Lee y borra la nota: el proyecto que hay que volver a abrir (si sigue ahí) y la versión, solo
/// si la instalación funcionó.
fn take_handover(note: &Path, current: &str) -> (Option<PathBuf>, Option<String>) {
    let Some(h) = std::fs::read(note).ok().and_then(|b| serde_json::from_slice::<Handover>(&b).ok()) else {
        return (None, None);
    };
    let _ = std::fs::remove_file(note);
    (h.project.filter(|p| p.is_file()), (h.version == current).then_some(h.version))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current: &'static str,
    /// Esta copia puede actualizarse (la del instalador .exe; no la del .msi ni una compilada aparte).
    supported: bool,
    /// Recién actualizada a esta versión (se dice una sola vez).
    updated_to: Option<String>,
}

#[tauri::command]
pub fn update_info() -> UpdateInfo {
    UpdateInfo {
        current: CURRENT,
        supported: release::installed(),
        updated_to: UPDATED_TO.lock().take(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

struct Installing;
impl Installing {
    fn begin() -> Self {
        INSTALLING.store(true, Ordering::Relaxed);
        Installing
    }
}
impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Progress {
    Downloading { done: u64, total: u64 },
    Installing,
}

async fn check() -> Result<Option<Available>, String> {
    let found = tauri::async_runtime::spawn_blocking(|| release::newer(release::latest(REPO, USER_AGENT)?, REPO, CURRENT, "es"))
        .await
        .map_err(|_| "server".to_string())??;
    let available = found.as_ref().map(|u| Available {
        version: u.version.to_string(),
        notes: u.notes.clone(),
        date: u.date.clone(),
    });
    *FOUND.lock() = found;
    Ok(available)
}

/// Lo que impide actualizar ahora mismo: el instalador cierra el editor (todas sus ventanas) y no
/// puede llevarse por delante cambios sin guardar, una exportación u otra ventana abierta.
fn obstacle(app: &AppHandle) -> Option<&'static str> {
    let editor = &app.state::<AppState>().editor;
    if editor.snapshot().is_ok_and(|s| s.dirty) {
        Some("unsaved")
    } else if editor.job_manager().is_exporting() {
        Some("jobsRunning")
    } else if other_windows() {
        Some("otherWindow")
    } else {
        None
    }
}

/// Si es un buen momento para instalar sola: nadie usa el equipo, no hay nada a medias y lo que
/// haya abierto está guardado en su archivo (se volverá a abrir).
fn quiet_moment(app: &AppHandle) -> bool {
    let editor = &app.state::<AppState>().editor;
    !HOLD.load(Ordering::Relaxed)
        && editor.job_manager().active_count() == 0
        && editor.snapshot().map_or(true, |s| s.path.is_some())
        && quiet::now()
        && obstacle(app).is_none()
}

/// Otro Astra Video Editor abierto (cada ventana es un proceso aparte).
#[cfg(windows)]
fn other_windows() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let Some(me) = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())) else {
        return true;
    };
    // SAFETY: la instantánea se comprueba, se recorre con una estructura que declara su tamaño y se
    // cierra una sola vez.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return true;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more && !found {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            found = entry.th32ProcessID != std::process::id() && name == me;
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(not(windows))]
fn other_windows() -> bool {
    false
}

/// La ventana dice si reiniciar ahora haría perder algo.
#[tauri::command]
pub fn update_hold(hold: bool) {
    HOLD.store(hold, Ordering::Relaxed);
}

/// Preferencias › Actualizaciones › «Buscar actualizaciones».
#[tauri::command]
pub async fn update_check() -> Result<Option<Available>, String> {
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    let _busy = BUSY.lock().await;
    check().await
}

/// Instala la versión encontrada; si aún no está aquí, la descarga antes. El avance sale como
/// `astra://update-progress`. Solo vuelve cuando no se pudo.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    if !release::installed() {
        return Err("unsupported".into());
    }
    // Puede que la descarga de fondo la tenga a medias: esperar es más rápido que fallar.
    let _busy = BUSY.lock().await;
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    if let Some(why) = obstacle(&app) {
        return Err(why.into());
    }
    let update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    let _installing = Installing::begin();
    tauri::async_runtime::spawn_blocking(move || {
        let path = match release::kept(&update, &folder()) {
            Some(path) => path,
            None => {
                let mut told: Option<std::time::Instant> = None;
                release::download(&update, &folder(), USER_AGENT, |done, total| {
                    if done >= total || told.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
                        told = Some(std::time::Instant::now());
                        let _ = app.emit(EVENT_PROGRESS, Progress::Downloading { done, total });
                    }
                })?
            }
        };
        hand_over(&app, &update, &path)
    })
    .await
    .map_err(|_| "install".to_string())?
    .map_err(str::to_string)
}

/// Comprueba el instalador una vez más, lo arranca y se va. Solo enseña una barra de progreso,
/// instala sobre esta copia y vuelve a abrir el editor. Bloquea.
fn hand_over(app: &AppHandle, update: &Update, installer: &Path) -> Result<(), &'static str> {
    // La descarga tarda: puede haber empezado algo mientras tanto.
    if let Some(why) = obstacle(app) {
        return Err(why);
    }
    let _ = app.emit(EVENT_PROGRESS, Progress::Installing);
    if !release::still_good(update, installer) {
        return Err("corrupt");
    }
    let state = app.state::<AppState>();
    let note = Handover {
        version: update.version.to_string(),
        project: state.editor.snapshot().ok().and_then(|s| s.path),
    };
    let _ = std::fs::write(handover_note(), serde_json::to_vec(&note).unwrap_or_default());
    let started = std::process::Command::new(installer)
        .args(["/P", "/UPDATE", "/R"])
        .current_dir(std::env::temp_dir())
        .spawn();
    if let Err(e) = started {
        log::warn!("No se pudo abrir el instalador: {e}");
        let _ = std::fs::remove_file(handover_note());
        return Err("install");
    }
    log::info!("Actualizando a {}", update.version);
    // El proyecto está guardado (lo ha dicho `obstacle`): cerrarlo quita su copia de recuperación.
    let _ = state.editor.close_project(false);
    state.allow_close.store(true, Ordering::SeqCst);
    state.editor.shutdown();
    app.exit(0);
    Ok(())
}

/// Primera mirada tras arrancar, y cada cuánto después mientras el editor está abierto.
const FIRST_LOOK: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(6 * 3600);

/// Si la persona quiere (Preferencias › Actualizaciones, activado de serie): una mirada poco
/// después de arrancar y cada 6 horas (con el reloj de pared, así que un equipo suspendido mira
/// al despertar). Una versión nueva se anuncia una vez y, con «Instalar solas» (activado de
/// serie), se descarga y se instala en el primer momento tranquilo.
pub fn start(app: &AppHandle) {
    std::thread::spawn(|| release::sweep(&folder(), CURRENT));
    if !cfg!(windows) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_LOOK).await;
        let mut last: Option<SystemTime> = None;
        let mut told: Option<String> = None;
        loop {
            let settings = app.state::<AppState>().editor.settings();
            let checking = settings.check_updates;
            let auto = checking && settings.auto_update && release::installed();
            if auto && READY.lock().is_some() && quiet_moment(&app) {
                install_by_itself(&app).await;
            }
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= EVERY));
            if due && checking {
                if let Ok(_busy) = BUSY.try_lock() {
                    last = look(&app, auto, &mut told).await.then(SystemTime::now);
                }
            }
            // Siestas cortas: manda el reloj de pared, así cuenta el tiempo suspendido; una versión
            // lista busca su momento cada minuto.
            let nap = if READY.lock().is_some() { 60 } else { 10 * 60 };
            tokio::time::sleep(Duration::from_secs(nap)).await;
        }
    });
}

async fn install_by_itself(app: &AppHandle) {
    let Ok(_busy) = BUSY.try_lock() else { return };
    let Some((update, path)) = READY.lock().take() else { return };
    let _installing = Installing::begin();
    // Sin dejar nota del intento, podría repetirse para siempre.
    if !release::note_tried(&tried_note(), &update.version) {
        return;
    }
    // Si sale bien, el editor se está cerrando; si no, queda para instalarla a mano.
    let app = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || hand_over(&app, &update, &path)).await;
    if let Ok(Err(why)) = done {
        log::warn!("La actualización no se instaló sola: {why}");
    }
}

/// Una mirada por su cuenta. `false` si no cuenta (aún no hay conexión, descarga cortada): la
/// siguiente siesta lo intenta otra vez, no dentro de seis horas.
async fn look(app: &AppHandle, auto: bool, told: &mut Option<String>) -> bool {
    let found = match check().await {
        Ok(Some(found)) => found,
        Ok(None) => return true,
        Err(e) => return e != "network",
    };
    let auto = auto && release::tried(&tried_note()).as_deref() != Some(found.version.as_str());
    if told.as_deref() != Some(found.version.as_str()) {
        let _ = app.emit(EVENT_AVAILABLE, json!({ "version": found.version, "notes": found.notes, "date": found.date, "auto": auto }));
        *told = Some(found.version.clone());
    }
    let have = READY.lock().as_ref().is_some_and(|(u, _)| u.version.to_string() == found.version);
    let update = FOUND.lock().clone();
    let (true, Some(update)) = (auto && !have, update) else { return true };
    let downloaded = tauri::async_runtime::spawn_blocking(move || {
        let path = match release::kept(&update, &folder()) {
            Some(path) => path,
            None => release::download(&update, &folder(), USER_AGENT, |_, _| {})?,
        };
        Ok::<_, &'static str>((update, path))
    })
    .await
    .unwrap_or(Err("disk"));
    match downloaded {
        Ok(ready) => {
            *READY.lock() = Some(ready);
            true
        }
        Err(e) => {
            log::warn!("No se pudo descargar la actualización: {e}");
            e != "network"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_comes_back_after_updating() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("nota.json");
        let project = dir.path().join("Mi vídeo.astra");
        std::fs::write(&project, b"{}").unwrap();
        let write = |version: &str| {
            let h = Handover { version: version.into(), project: Some(project.clone()) };
            std::fs::write(&note, serde_json::to_vec(&h).unwrap()).unwrap();
        };
        write("9.0.0");
        assert_eq!(take_handover(&note, "9.0.0"), (Some(project.clone()), Some("9.0.0".into())));
        // Una sola vez.
        assert_eq!(take_handover(&note, "9.0.0"), (None, None));
        // La instalación no funcionó: vuelve el proyecto, pero no se anuncia nada.
        write("9.0.0");
        assert_eq!(take_handover(&note, "8.0.0"), (Some(project.clone()), None));
        // El proyecto ya no está.
        write("9.0.0");
        std::fs::remove_file(&project).unwrap();
        assert_eq!(take_handover(&note, "9.0.0"), (None, Some("9.0.0".into())));
    }

    #[test]
    fn looking_for_other_windows_works() {
        // El propio proceso de pruebas no cuenta como otra ventana.
        let _ = other_windows();
    }
}
