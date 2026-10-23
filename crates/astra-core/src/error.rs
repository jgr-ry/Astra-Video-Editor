//! Errores del núcleo.
//!
//! Cada variante tiene un `code` estable que la interfaz usa para decidir qué
//! hacer (por ejemplo, pedir confirmación ante `fingerprint_mismatch`) y un
//! mensaje legible en español para mostrar al usuario.

use serde::Serialize;
use std::path::PathBuf;

pub type Result<T, E = AstraError> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum AstraError {
    #[error("No se encontró FFmpeg. Instálalo o ejecuta scripts/fetch-ffmpeg.ps1 para incluirlo en la aplicación.")]
    FfmpegMissing,

    #[error("FFmpeg falló: {0}")]
    Ffmpeg(String),

    #[error("La operación se canceló.")]
    Cancelled,

    #[error("La operación tardó demasiado y se detuvo: {0}")]
    Timeout(String),

    #[error("No existe el archivo: {}", .0.display())]
    NotFound(PathBuf),

    #[error("El archivo no es un medio compatible o está dañado: {0}")]
    UnsupportedMedia(String),

    #[error("No se pudo leer el proyecto: {0}")]
    InvalidProject(String),

    #[error("Este proyecto se creó con una versión más reciente de Astra (formato {found}; esta versión admite hasta el {supported}). Actualiza la aplicación para abrirlo.")]
    ProjectTooNew { found: u32, supported: u32 },

    #[error("No hay ningún proyecto abierto.")]
    NoProject,

    #[error("El proyecto abierto tiene cambios sin guardar. Guárdalo o descarta los cambios antes de continuar.")]
    UnsavedChanges,

    #[error("El proyecto todavía no se ha guardado en disco.")]
    ProjectNotSaved,

    #[error("No se encontró el elemento solicitado ({0}).")]
    UnknownId(String),

    #[error("El archivo elegido no coincide con el original (contenido distinto). Confirma si quieres usarlo igualmente.")]
    FingerprintMismatch,

    #[error("No hay espacio suficiente en disco: se necesitan {needed} bytes y hay {available} disponibles.")]
    InsufficientSpace { needed: u64, available: u64 },

    #[error("{0}")]
    InvalidInput(String),

    #[error("Error de entrada/salida: {0}")]
    Io(#[from] std::io::Error),

    #[error("Error de formato JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl AstraError {
    /// Código estable para la interfaz.
    pub fn code(&self) -> &'static str {
        match self {
            AstraError::FfmpegMissing => "ffmpeg_missing",
            AstraError::Ffmpeg(_) => "ffmpeg_failed",
            AstraError::Cancelled => "cancelled",
            AstraError::Timeout(_) => "timeout",
            AstraError::NotFound(_) => "not_found",
            AstraError::UnsupportedMedia(_) => "unsupported_media",
            AstraError::InvalidProject(_) => "invalid_project",
            AstraError::ProjectTooNew { .. } => "project_too_new",
            AstraError::NoProject => "no_project",
            AstraError::UnsavedChanges => "unsaved_changes",
            AstraError::ProjectNotSaved => "project_not_saved",
            AstraError::UnknownId(_) => "unknown_id",
            AstraError::FingerprintMismatch => "fingerprint_mismatch",
            AstraError::InsufficientSpace { .. } => "insufficient_space",
            AstraError::InvalidInput(_) => "invalid_input",
            AstraError::Io(_) => "io",
            AstraError::Json(_) => "json",
        }
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
        }
    }
}

/// Forma serializable de un error, tal y como la recibe la interfaz.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}
