//! Copias de recuperación (autoguardado).
//!
//! El autoguardado nunca sobrescribe el archivo del usuario: escribe una copia
//! en la carpeta de recuperación. Al guardar o cerrar con normalidad se borra.
//! Si la aplicación se cierra de forma inesperada, la copia sigue ahí y se
//! ofrece al volver a abrir Astra.

use crate::project::format::{self, write_atomic};
use crate::project::Project;
use crate::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryInfo {
    pub project_id: Uuid,
    pub project_name: String,
    /// Archivo original del proyecto (`None` si nunca se guardó).
    pub original_path: Option<PathBuf>,
    pub saved_at: DateTime<Utc>,
    pub media_count: usize,
}

pub struct RecoveryStore {
    dir: PathBuf,
}

impl RecoveryStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("recovery"),
        }
    }

    fn project_file(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("{id}.astra"))
    }

    fn meta_file(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    pub fn write(&self, project: &Project, original_path: Option<&Path>) -> Result<()> {
        let info = RecoveryInfo {
            project_id: project.id,
            project_name: project.name.clone(),
            original_path: original_path.map(Path::to_path_buf),
            saved_at: Utc::now(),
            media_count: project.media.len(),
        };
        // Primero el proyecto, después la ficha: una ficha siempre apunta a un proyecto completo.
        format::save(project, &self.project_file(project.id), false)?;
        write_atomic(&self.meta_file(project.id), &serde_json::to_vec_pretty(&info)?, false)
    }

    pub fn remove(&self, id: Uuid) {
        let _ = std::fs::remove_file(self.meta_file(id));
        let _ = std::fs::remove_file(self.project_file(id));
    }

    pub fn load(&self, id: Uuid) -> Result<(Project, RecoveryInfo)> {
        let info: RecoveryInfo = serde_json::from_slice(&std::fs::read(self.meta_file(id))?)?;
        let project = format::load(&self.project_file(id))?;
        Ok((project, info))
    }

    pub fn get(&self, id: Uuid) -> Option<RecoveryInfo> {
        let info: RecoveryInfo = serde_json::from_slice(&std::fs::read(self.meta_file(id)).ok()?).ok()?;
        self.project_file(id).is_file().then_some(info)
    }

    /// Copias que merece la pena ofrecer: las de proyectos sin guardar y las más
    /// recientes que su archivo original.
    pub fn list_offerable(&self, exclude: Option<Uuid>) -> Vec<RecoveryInfo> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<RecoveryInfo> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_slice::<RecoveryInfo>(&std::fs::read(e.path()).ok()?).ok())
            .filter(|info| Some(info.project_id) != exclude)
            .filter(|info| self.project_file(info.project_id).is_file())
            .filter(is_newer_than_original)
            .collect();
        out.sort_by_key(|info| std::cmp::Reverse(info.saved_at));
        out
    }
}

pub fn is_newer_than_original(info: &RecoveryInfo) -> bool {
    let Some(original) = &info.original_path else { return true };
    match std::fs::metadata(original).and_then(|m| m.modified()) {
        Ok(modified) => DateTime::<Utc>::from(modified) < info.saved_at,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectSettings;

    #[test]
    fn write_list_load_remove() {
        let data = tempfile::tempdir().unwrap();
        let store = RecoveryStore::new(data.path());
        let p = Project::new("Sin guardar", ProjectSettings::default());
        store.write(&p, None).unwrap();

        let list = store.list_offerable(None);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].project_name, "Sin guardar");
        assert!(store.list_offerable(Some(p.id)).is_empty(), "no se ofrece el proyecto abierto");

        let (loaded, _) = store.load(p.id).unwrap();
        assert_eq!(loaded, p);
        store.remove(p.id);
        assert!(store.list_offerable(None).is_empty());
    }

    #[test]
    fn stale_copy_older_than_original_is_not_offered() {
        let data = tempfile::tempdir().unwrap();
        let store = RecoveryStore::new(data.path());
        let original = data.path().join("p.astra");
        let p = Project::new("P", ProjectSettings::default());
        store.write(&p, Some(&original)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        format::save(&p, &original, false).unwrap(); // el usuario guardó después
        assert!(store.list_offerable(None).is_empty());
    }
}
