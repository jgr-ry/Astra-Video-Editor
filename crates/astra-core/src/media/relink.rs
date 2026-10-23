//! Localización de medios que ya no están en su ruta original.

use super::{Fingerprint, MediaItem};
use crate::cancel::CancelToken;
use crate::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAX_SCANNED_FILES: usize = 200_000;
const MAX_DEPTH: usize = 12;

/// Intenta resolver la ruta de un medio ausente usando su ruta relativa al
/// proyecto (por si se movió la carpeta completa). Solo acepta el archivo si
/// su huella coincide.
pub fn resolve_relative(item: &MediaItem, project_dir: &Path) -> Option<PathBuf> {
    let rel = item.relative_path.as_ref()?;
    let candidate = project_dir.join(rel);
    if candidate.is_file() && Fingerprint::compute(&candidate).ok().as_ref() == Some(&item.fingerprint) {
        Some(candidate)
    } else {
        None
    }
}

/// Busca en una carpeta (recursivamente) los medios ausentes indicados.
/// Compara nombre de archivo y tamaño y confirma con la huella completa.
/// Devuelve un mapa id → nueva ruta para los encontrados.
pub fn search_folder(missing: &[&MediaItem], folder: &Path, cancel: &CancelToken) -> Result<HashMap<Uuid, PathBuf>> {
    // Índice: (nombre en minúsculas, tamaño) → medios buscados.
    let mut wanted: HashMap<(String, u64), Vec<&MediaItem>> = HashMap::new();
    let mut by_size: HashMap<u64, Vec<&MediaItem>> = HashMap::new();
    for item in missing {
        if let Some(name) = item.path.file_name() {
            wanted
                .entry((name.to_string_lossy().to_lowercase(), item.fingerprint.size))
                .or_default()
                .push(item);
        }
        by_size.entry(item.fingerprint.size).or_default().push(item);
    }

    let mut found: HashMap<Uuid, PathBuf> = HashMap::new();
    let mut renamed_candidates: Vec<(PathBuf, u64)> = Vec::new();
    let mut scanned = 0usize;
    let mut stack = vec![(folder.to_path_buf(), 0usize)];

    while let Some((dir, depth)) = stack.pop() {
        cancel.check()?;
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            scanned += 1;
            if scanned > MAX_SCANNED_FILES || found.len() == missing.len() {
                break;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let key = (entry.file_name().to_string_lossy().to_lowercase(), meta.len());
            if let Some(items) = wanted.get(&key) {
                confirm(items, &path, &mut found);
            } else if by_size.contains_key(&meta.len()) {
                // Puede ser el mismo archivo renombrado: se comprueba al final.
                renamed_candidates.push((path, meta.len()));
            }
        }
    }

    // Segunda pasada: archivos renombrados con el mismo tamaño y la misma huella.
    for (path, size) in renamed_candidates {
        cancel.check()?;
        if found.len() == missing.len() {
            break;
        }
        if let Some(items) = by_size.get(&size) {
            confirm(items, &path, &mut found);
        }
    }
    Ok(found)
}

fn confirm(items: &[&MediaItem], path: &Path, found: &mut HashMap<Uuid, PathBuf>) {
    let pending: Vec<_> = items.iter().filter(|i| !found.contains_key(&i.id)).collect();
    if pending.is_empty() {
        return;
    }
    let Ok(fp) = Fingerprint::compute(path) else { return };
    for item in pending {
        if item.fingerprint == fp {
            found.insert(item.id, path.to_path_buf());
        }
    }
}
