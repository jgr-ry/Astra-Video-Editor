//! Expansión de rutas a importar (archivos y carpetas) y filtrado por extensión.

use std::path::{Path, PathBuf};

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv", "flv", "mts", "m2ts", "ts", "mpg", "mpeg", "3gp",
    "mxf", "ogv", "gif",
];
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "aac", "m4a", "flac", "ogg", "opus", "wma", "aif", "aiff",
];
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];

/// Límite de archivos al recorrer una carpeta, para no colgar la importación
/// si el usuario arrastra por error una unidad completa.
pub const MAX_FILES_PER_FOLDER_IMPORT: usize = 10_000;

pub fn extension_of(path: &Path) -> Option<String> {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase())
}

pub fn is_known_media_extension(path: &Path) -> bool {
    extension_of(path).is_some_and(|e| {
        VIDEO_EXTENSIONS.contains(&e.as_str())
            || AUDIO_EXTENSIONS.contains(&e.as_str())
            || IMAGE_EXTENSIONS.contains(&e.as_str())
    })
}

pub fn is_image_extension(path: &Path) -> bool {
    extension_of(path).is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.as_str()))
}

/// Convierte la selección del usuario en una lista de archivos.
///
/// - Los archivos elegidos explícitamente se incluyen siempre (aunque su
///   extensión sea desconocida: FFprobe decidirá si son válidos).
/// - Las carpetas se recorren recursivamente y solo aportan archivos con
///   extensiones multimedia conocidas, ignorando archivos ocultos.
pub fn expand_import_paths(paths: &[PathBuf]) -> (Vec<PathBuf>, bool) {
    let mut out = Vec::new();
    let mut truncated = false;
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out, &mut truncated, 0);
        } else {
            out.push(p.clone());
        }
    }
    (out, truncated)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, truncated: &mut bool, depth: usize) {
    if depth > 16 || *truncated {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if out.len() >= MAX_FILES_PER_FOLDER_IMPORT {
            *truncated = true;
            return;
        }
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            walk(&path, out, truncated, depth + 1);
        } else if is_known_media_extension(&path) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_keep_only_media_explicit_files_always_kept() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        for name in ["a.MP4", "b.txt", ".hidden.mp4"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        std::fs::write(sub.join("c.wav"), b"x").unwrap();
        let explicit = dir.path().join("notes.xyz");
        std::fs::write(&explicit, b"x").unwrap();

        let (files, truncated) = expand_import_paths(&[dir.path().join("sub"), explicit.clone()]);
        assert!(!truncated);
        assert_eq!(files, vec![sub.join("c.wav"), explicit]);

        let (files, _) = expand_import_paths(&[dir.path().to_path_buf()]);
        let names: Vec<_> = files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["a.MP4", "c.wav"]);
    }
}
