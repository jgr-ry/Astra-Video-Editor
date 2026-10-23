//! Lista de proyectos recientes.

use crate::project::format::write_atomic;
use crate::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    pub opened_at: DateTime<Utc>,
    /// Calculado al leer la lista; no se guarda.
    #[serde(default, skip_deserializing)]
    pub exists: bool,
}

pub struct RecentStore {
    path: PathBuf,
}

impl RecentStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            path: config_dir.join("recent-projects.json"),
        }
    }

    pub fn list(&self) -> Vec<RecentProject> {
        let mut list: Vec<RecentProject> = std::fs::read(&self.path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for r in &mut list {
            r.exists = r.path.is_file();
        }
        list
    }

    pub fn add(&self, path: &Path, name: &str) -> Result<()> {
        let mut list = self.list();
        list.retain(|r| !same_path(&r.path, path));
        list.insert(
            0,
            RecentProject {
                path: path.to_path_buf(),
                name: name.to_string(),
                opened_at: Utc::now(),
                exists: true,
            },
        );
        list.truncate(MAX_RECENT);
        self.write(&list)
    }

    pub fn remove(&self, path: &Path) -> Result<()> {
        let mut list = self.list();
        list.retain(|r| !same_path(&r.path, path));
        self.write(&list)
    }

    fn write(&self, list: &[RecentProject]) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(list)?, false)
    }
}

/// Windows no distingue mayúsculas en las rutas.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_recent_first_without_duplicates_and_capped() {
        let dir = tempfile::tempdir().unwrap();
        let store = RecentStore::new(dir.path());
        for i in 0..20 {
            store.add(&dir.path().join(format!("p{i}.astra")), &format!("P{i}")).unwrap();
        }
        store.add(&dir.path().join("p5.astra"), "P5").unwrap();
        let list = store.list();
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].name, "P5");
        assert_eq!(list.iter().filter(|r| r.name == "P5").count(), 1);
        assert!(!list[0].exists, "el archivo no existe en disco");
        store.remove(&dir.path().join("p5.astra")).unwrap();
        assert_eq!(store.list()[0].name, "P19");
    }
}
