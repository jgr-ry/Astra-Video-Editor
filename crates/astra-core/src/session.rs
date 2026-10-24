//! Sesión de edición: el proyecto abierto, su historial y el estado en
//! tiempo de ejecución de sus medios.

use crate::media::assets::CacheDirs;
use crate::media::{support, MediaRuntime};
use crate::project::Project;
use crate::Result;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

/// Máximo de pasos de deshacer. El historial guarda instantáneas completas del
/// proyecto, lo que garantiza que deshacer restaura exactamente el estado anterior.
pub const MAX_UNDO: usize = 100;

#[derive(Debug, Clone)]
struct HistoryEntry {
    label: String,
    group: Option<String>,
    project: Project,
    state_id: u64,
}

pub struct Session {
    pub project: Project,
    /// Archivo en disco (`None` si nunca se ha guardado).
    pub path: Option<PathBuf>,
    /// Contador monótono de cambios (incluye cambios de estado no guardables).
    revision: u64,
    /// Identificador del contenido actual; deshacer recupera identificadores anteriores.
    state_id: u64,
    next_state_id: u64,
    saved_state_id: Option<u64>,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    pub runtime: HashMap<Uuid, MediaRuntime>,
}

/// Lo que la interfaz necesita para pintar el proyecto.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSnapshot {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub revision: u64,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub media_runtime: HashMap<Uuid, MediaRuntime>,
}

impl Session {
    /// `saved` indica que no hay cambios pendientes: el proyecto coincide con lo
    /// que hay en `path`, o es un proyecto nuevo todavía vacío de cambios.
    pub fn new(project: Project, path: Option<PathBuf>, saved: bool) -> Self {
        Self {
            project,
            path,
            revision: 1,
            state_id: 1,
            next_state_id: 2,
            saved_state_id: saved.then_some(1),
            undo: Vec::new(),
            redo: Vec::new(),
            runtime: HashMap::new(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.saved_state_id != Some(self.state_id)
    }

    pub fn mark_saved(&mut self) {
        self.saved_state_id = Some(self.state_id);
        self.revision += 1;
    }

    /// Aplica un cambio deshacible. Si `f` falla, el proyecto queda intacto.
    /// Los cambios con el mismo `group` consecutivos forman un único paso de
    /// deshacer (por ejemplo, todos los archivos de una misma importación).
    pub fn mutate<T>(&mut self, label: &str, group: Option<&str>, f: impl FnOnce(&mut Project) -> Result<T>) -> Result<T> {
        self.mutate_labeled(group, |p| f(p).map(|v| (v, label.to_string())))
    }

    /// Como [`Session::mutate`], pero el nombre del paso de deshacer lo decide
    /// la propia operación (p. ej. «Dividir» o «Mover clips»).
    pub fn mutate_labeled<T>(&mut self, group: Option<&str>, f: impl FnOnce(&mut Project) -> Result<(T, String)>) -> Result<T> {
        let before = self.project.clone();
        // Un fallo de programación dentro de una operación no debe dejar el proyecto
        // a medio cambiar: se restaura el estado anterior y se informa como error.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut self.project))).unwrap_or_else(|panic| {
            let msg = panic.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
            log::error!("Pánico en una operación del proyecto: {msg}");
            Err(crate::AstraError::InvalidInput("No se pudo completar la operación por un error interno. El proyecto no ha cambiado.".into()))
        });
        match result {
            Ok((value, label)) => {
                let label = label.as_str();
                let same_group = group.is_some()
                    && self.redo.is_empty()
                    && self.undo.last().is_some_and(|e| e.group.as_deref() == group);
                if !same_group {
                    self.undo.push(HistoryEntry {
                        label: label.to_string(),
                        group: group.map(str::to_string),
                        project: before,
                        state_id: self.state_id,
                    });
                    if self.undo.len() > MAX_UNDO {
                        self.undo.remove(0);
                    }
                }
                self.redo.clear();
                self.state_id = self.next_state_id;
                self.next_state_id += 1;
                self.revision += 1;
                Ok(value)
            }
            Err(e) => {
                self.project = before;
                Err(e)
            }
        }
    }

    /// Cambio no deshacible del contenido (p. ej. reubicación automática al abrir).
    pub fn mutate_untracked(&mut self, f: impl FnOnce(&mut Project)) {
        f(&mut self.project);
        self.state_id = self.next_state_id;
        self.next_state_id += 1;
        self.revision += 1;
    }

    /// Notifica un cambio que no afecta al contenido guardado (miniatura lista…).
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo.pop() else { return false };
        let current = std::mem::replace(&mut self.project, entry.project);
        self.redo.push(HistoryEntry {
            label: entry.label,
            group: None,
            project: current,
            state_id: self.state_id,
        });
        self.state_id = entry.state_id;
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.redo.pop() else { return false };
        let current = std::mem::replace(&mut self.project, entry.project);
        self.undo.push(HistoryEntry {
            label: entry.label,
            group: None,
            project: current,
            state_id: self.state_id,
        });
        self.state_id = entry.state_id;
        self.revision += 1;
        true
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    /// Recalcula el estado de todos los medios (archivo presente, recursos en caché…).
    pub fn refresh_runtime(&mut self, cache: &CacheDirs) {
        self.runtime = self
            .project
            .media
            .iter()
            .map(|m| (m.id, compute_runtime(m, cache)))
            .collect();
    }

    /// Calcula el estado solo de los medios que no lo tienen (tras deshacer o importar).
    pub fn fill_missing_runtime(&mut self, cache: &CacheDirs) {
        let ids: std::collections::HashSet<Uuid> = self.project.media.iter().map(|m| m.id).collect();
        self.runtime.retain(|id, _| ids.contains(id));
        for m in &self.project.media {
            self.runtime.entry(m.id).or_insert_with(|| compute_runtime(m, cache));
        }
    }

    pub fn refresh_media_runtime(&mut self, id: Uuid, cache: &CacheDirs) {
        if let Some(m) = self.project.media(id) {
            self.runtime.insert(id, compute_runtime(m, cache));
        }
    }

    pub fn snapshot(&self) -> ProjectSnapshot {
        ProjectSnapshot {
            project: self.project.clone(),
            path: self.path.clone(),
            dirty: self.is_dirty(),
            revision: self.revision,
            undo_label: self.undo_label().map(str::to_string),
            redo_label: self.redo_label().map(str::to_string),
            media_runtime: self.runtime.clone(),
        }
    }
}

pub fn compute_runtime(m: &crate::media::MediaItem, cache: &CacheDirs) -> MediaRuntime {
    let meta = std::fs::metadata(&m.path).ok().filter(|md| md.is_file());
    let thumb = cache.thumbnail_path(&m.fingerprint);
    let wave = cache.waveform_path(&m.fingerprint);
    let strip = cache.filmstrip_path(&m.fingerprint);
    MediaRuntime {
        online: meta.is_some(),
        changed: meta.is_some_and(|md| md.len() != m.fingerprint.size),
        preview: support::classify(m.kind, &m.info, &m.path),
        thumbnail: thumb.is_file().then_some(thumb),
        waveform: wave.is_file().then_some(wave),
        proxy: cache.existing_proxy(&m.fingerprint),
        filmstrip: strip.is_file().then_some(strip),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Bin, ProjectSettings};
    use crate::AstraError;

    fn add_bin(s: &mut Session, name: &str, group: Option<&str>) {
        s.mutate("Nueva carpeta", group, |p| {
            p.bins.push(Bin { id: Uuid::new_v4(), name: name.into(), parent_id: None });
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn undo_redo_restore_exact_states_and_dirty_flag() {
        let mut s = Session::new(Project::new("P", ProjectSettings::default()), None, true);
        assert!(!s.is_dirty());
        add_bin(&mut s, "A", None);
        add_bin(&mut s, "B", None);
        assert!(s.is_dirty());
        let after_b = s.project.clone();

        assert!(s.undo());
        assert_eq!(s.project.bins.len(), 1);
        assert!(s.undo());
        assert!(s.project.bins.is_empty());
        assert!(!s.is_dirty(), "volver al estado guardado no es un cambio");
        assert!(!s.undo());

        assert!(s.redo());
        assert!(s.redo());
        assert_eq!(s.project, after_b);
        assert!(s.is_dirty());

        // Un cambio nuevo invalida el rehacer.
        s.undo();
        add_bin(&mut s, "C", None);
        assert!(!s.redo());
    }

    #[test]
    fn failed_mutation_leaves_project_untouched() {
        let mut s = Session::new(Project::new("P", ProjectSettings::default()), None, true);
        let before = s.project.clone();
        let r: Result<()> = s.mutate("x", None, |p| {
            p.name = "cambiado".into();
            Err(AstraError::InvalidInput("no".into()))
        });
        assert!(r.is_err());
        assert_eq!(s.project, before);
        assert!(!s.is_dirty());
        assert!(s.undo_label().is_none());
    }

    #[test]
    fn grouped_changes_are_one_undo_step() {
        let mut s = Session::new(Project::new("P", ProjectSettings::default()), None, true);
        add_bin(&mut s, "A", Some("import-1"));
        add_bin(&mut s, "B", Some("import-1"));
        add_bin(&mut s, "C", Some("import-1"));
        assert_eq!(s.project.bins.len(), 3);
        s.undo();
        assert!(s.project.bins.is_empty());
    }
}
