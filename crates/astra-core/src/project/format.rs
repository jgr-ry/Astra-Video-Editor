//! Lectura, escritura y migración del formato de proyecto `.astra`.
//!
//! El archivo es JSON UTF-8 legible (documentado en `docs/PROJECT_FORMAT.md`).
//! Guardar es atómico: se escribe un archivo temporal, se fuerza a disco y se
//! renombra sobre el destino, conservando la versión anterior como `.astra.bak`.
//! Un corte de luz a mitad de guardado nunca deja el proyecto corrupto.

use super::Project;
use crate::{AstraError, Result};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FORMAT_ID: &str = "astra-project";
pub const PROJECT_EXTENSION: &str = "astra";
/// Versión actual del formato. Increméntala al cambiar la estructura de forma
/// incompatible y añade la migración correspondiente en [`MIGRATIONS`].
pub const CURRENT_FORMAT_VERSION: u32 = 4;

/// Migración de la versión N a la N+1, operando sobre el JSON sin tipar para
/// poder leer estructuras que ya no existen en el modelo actual.
type Migration = fn(Value) -> Result<Value>;

/// `MIGRATIONS[i]` convierte la versión `i + 1` en la `i + 2`.
const MIGRATIONS: &[Migration] = &[v1_to_v2, v2_to_v3, v3_to_v4];

/// Versión 2: añade la línea de tiempo. Un proyecto de la versión 1 no tenía
/// clips, así que recibe la secuencia inicial (una pista de vídeo y una de audio).
/// Subir la versión hace que una Astra antigua rechace el archivo en lugar de
/// abrirlo, ignorar la línea de tiempo y perderla al guardar.
fn v1_to_v2(mut v: Value) -> Result<Value> {
    if v.get("timeline").is_none() {
        v["timeline"] = serde_json::to_value(crate::timeline::Timeline::with_default_tracks())?;
    }
    Ok(v)
}

/// Versión 3: aspecto de los clips (encuadre, transformación, color, animaciones),
/// textos, transiciones, velocidad y fundidos de audio. Todos los campos nuevos
/// tienen valores neutros por defecto, así que no hay nada que convertir; subir
/// la versión protege a los proyectos de abrirse en una Astra que los ignoraría.
fn v2_to_v3(v: Value) -> Result<Value> {
    Ok(v)
}

/// Versión 4: fotogramas clave, modos de fusión y clave de color en el aspecto de
/// los clips. Campos opcionales con valores neutros: no hay nada que convertir.
fn v3_to_v4(v: Value) -> Result<Value> {
    Ok(v)
}

const _: () = assert!(MIGRATIONS.len() as u32 + 1 == CURRENT_FORMAT_VERSION);

/// Lee un proyecto desde disco aplicando las migraciones necesarias.
pub fn load(path: &Path) -> Result<Project> {
    let bytes = fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => AstraError::NotFound(path.to_path_buf()),
        _ => AstraError::Io(e),
    })?;
    from_bytes(&bytes)
}

pub fn from_bytes(bytes: &[u8]) -> Result<Project> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| AstraError::InvalidProject(format!("el archivo no es JSON válido ({e})")))?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT_ID) {
        return Err(AstraError::InvalidProject("no es un proyecto de Astra".into()));
    }
    let version = value
        .get("formatVersion")
        .and_then(Value::as_u64)
        .ok_or_else(|| AstraError::InvalidProject("falta la versión del formato".into()))? as u32;
    let migrated = migrate(value, version)?;
    let mut project: Project = serde_json::from_value(migrated)
        .map_err(|e| AstraError::InvalidProject(format!("estructura inesperada ({e})")))?;
    // Unos ajustes imposibles (p. ej. 0 fps) romperían más tarde cualquier cálculo de tiempos.
    project.settings.validate().map_err(|e| AstraError::InvalidProject(format!("ajustes de la secuencia no válidos: {e}")))?;
    for note in project.repair() {
        log::warn!("Proyecto reparado al abrir: {note}");
    }
    Ok(project)
}

fn migrate(mut value: Value, from: u32) -> Result<Value> {
    if from == 0 {
        return Err(AstraError::InvalidProject("versión de formato desconocida (0)".into()));
    }
    if from > CURRENT_FORMAT_VERSION {
        return Err(AstraError::ProjectTooNew {
            found: from,
            supported: CURRENT_FORMAT_VERSION,
        });
    }
    for (i, step) in MIGRATIONS.iter().enumerate().skip(from as usize - 1) {
        value = step(value)?;
        value["formatVersion"] = Value::from(i as u32 + 2);
        log::info!("Proyecto migrado al formato {}", i + 2);
    }
    Ok(value)
}

pub fn to_bytes(project: &Project) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(project)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Guarda de forma atómica. Si `keep_backup` es verdadero, la versión anterior
/// queda como `<archivo>.bak`.
pub fn save(project: &Project, path: &Path, keep_backup: bool) -> Result<()> {
    let bytes = to_bytes(project)?;
    write_atomic(path, &bytes, keep_backup)
}

/// Escritura atómica genérica (también se usa para ajustes y recuperación).
pub fn write_atomic(path: &Path, bytes: &[u8], keep_backup: bool) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| AstraError::InvalidInput("ruta de guardado inválida".into()))?;
    fs::create_dir_all(dir)?;

    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = dir.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    {
        let mut f = File::create(&temp)?;
        if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
            drop(f);
            let _ = fs::remove_file(&temp);
            return Err(map_write_error(e));
        }
    }
    if keep_backup && path.is_file() {
        let _ = fs::copy(path, backup_path(path));
    }
    if let Err(e) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(map_write_error(e));
    }
    Ok(())
}

fn map_write_error(e: std::io::Error) -> AstraError {
    // ERROR_DISK_FULL (112) en Windows, ENOSPC (28) en Unix.
    match e.raw_os_error() {
        Some(112) if cfg!(windows) => AstraError::InsufficientSpace { needed: 0, available: 0 },
        Some(28) if cfg!(unix) => AstraError::InsufficientSpace { needed: 0, available: 0 },
        _ => AstraError::Io(e),
    }
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

/// Asegura la extensión `.astra` en una ruta elegida por el usuario.
pub fn with_project_extension(path: &Path) -> PathBuf {
    match path.extension() {
        Some(ext) if ext.eq_ignore_ascii_case(PROJECT_EXTENSION) => path.to_path_buf(),
        _ => {
            let mut s = path.as_os_str().to_owned();
            s.push(".");
            s.push(PROJECT_EXTENSION);
            PathBuf::from(s)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Bin, Collection, ProjectSettings};

    #[test]
    fn roundtrip_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.astra");
        let mut p = Project::new("Demo", ProjectSettings::default());
        save(&p, &path, true).unwrap();
        assert_eq!(load(&path).unwrap(), p);
        assert!(!backup_path(&path).exists(), "no hay versión anterior que respaldar");

        p.name = "Demo 2".into();
        save(&p, &path, true).unwrap();
        assert_eq!(load(&path).unwrap().name, "Demo 2");
        assert_eq!(load(&backup_path(&path)).unwrap().name, "Demo");
        // No quedan temporales.
        let leftovers: Vec<_> = fs::read_dir(dir.path()).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn rejects_foreign_newer_and_broken_files() {
        assert!(matches!(from_bytes(b"{\"hello\":1}"), Err(AstraError::InvalidProject(_))));
        assert!(matches!(from_bytes(b"not json"), Err(AstraError::InvalidProject(_))));
        let mut v = serde_json::to_value(Project::new("X", ProjectSettings::default())).unwrap();
        v["formatVersion"] = Value::from(CURRENT_FORMAT_VERSION + 1);
        let err = from_bytes(&serde_json::to_vec(&v).unwrap()).unwrap_err();
        assert!(matches!(err, AstraError::ProjectTooNew { .. }));
        assert_eq!(err.code(), "project_too_new");
    }

    #[test]
    fn repairs_dangling_references_on_load() {
        let mut p = Project::new("X", ProjectSettings::default());
        let a = uuid::Uuid::new_v4();
        let b = uuid::Uuid::new_v4();
        // Ciclo a → b → a y una colección con un medio inexistente.
        p.bins.push(Bin { id: a, name: "A".into(), parent_id: Some(b) });
        p.bins.push(Bin { id: b, name: "B".into(), parent_id: Some(a) });
        p.collections.push(Collection { id: uuid::Uuid::new_v4(), name: "C".into(), media_ids: vec![uuid::Uuid::new_v4()] });
        let loaded = from_bytes(&to_bytes(&p).unwrap()).unwrap();
        assert!(loaded.bins.iter().any(|b| b.parent_id.is_none()));
        assert!(loaded.collections[0].media_ids.is_empty());
    }

    #[test]
    fn rejects_impossible_sequence_settings() {
        let mut p = Project::new("x", ProjectSettings::default());
        p.settings.frame_rate.num = 0;
        let bytes = serde_json::to_vec(&p).unwrap();
        assert!(matches!(from_bytes(&bytes), Err(AstraError::InvalidProject(_))));
    }

    #[test]
    fn migrates_version_1_projects() {
        // Proyecto tal y como lo guardaba Astra 0.1 (formato 1, sin línea de tiempo).
        let v1 = br#"{
            "format": "astra-project", "formatVersion": 1,
            "id": "6a3f1f9e-2f0e-4d43-9f0c-1b2c3d4e5f60", "name": "Antiguo",
            "createdAt": "2026-10-23T00:00:00Z", "modifiedAt": "2026-10-23T00:00:00Z",
            "appVersion": "0.1.0",
            "settings": {"width": 1920, "height": 1080, "frameRate": {"num": 30, "den": 1}, "sampleRate": 48000, "audioChannels": 2},
            "media": [], "bins": [{"id": "6a3f1f9e-2f0e-4d43-9f0c-1b2c3d4e5f61", "name": "Planos", "parentId": null}], "collections": []
        }"#;
        let p = from_bytes(v1).unwrap();
        assert_eq!(p.format_version, CURRENT_FORMAT_VERSION);
        assert_eq!(p.name, "Antiguo");
        assert_eq!(p.bins.len(), 1);
        let kinds: Vec<_> = p.timeline.tracks.iter().map(|t| t.kind).collect();
        assert_eq!(kinds, vec![crate::timeline::TrackKind::Video, crate::timeline::TrackKind::Audio]);
        // Guardado de nuevo, ya es formato 2 y se lee igual.
        let again = from_bytes(&to_bytes(&p).unwrap()).unwrap();
        assert_eq!(again, p);
    }

    #[test]
    fn extension_is_added_once() {
        assert_eq!(with_project_extension(Path::new("/x/a")), PathBuf::from("/x/a.astra"));
        assert_eq!(with_project_extension(Path::new("/x/a.ASTRA")), PathBuf::from("/x/a.ASTRA"));
        assert_eq!(with_project_extension(Path::new("/x/a.b")), PathBuf::from("/x/a.b.astra"));
    }
}
