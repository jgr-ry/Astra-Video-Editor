//! Biblioteca multimedia: modelo de los medios importados y su análisis.

pub mod assets;
pub mod fingerprint;
pub mod probe;
pub mod process;
pub mod relink;
pub mod scan;
pub mod support;

use crate::rational::Rational;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

pub use fingerprint::Fingerprint;
pub use support::PreviewSupport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

/// Un archivo importado en la biblioteca del proyecto.
///
/// Astra nunca modifica el archivo original: el proyecto solo guarda su ruta,
/// una huella para reconocerlo si se mueve y los metadatos analizados.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: Uuid,
    /// Nombre visible en la biblioteca (editable; no cambia el archivo).
    pub name: String,
    /// Ruta absoluta del archivo original.
    pub path: PathBuf,
    /// Ruta relativa a la carpeta del proyecto en el último guardado. Permite
    /// encontrar los medios si se mueve la carpeta completa del proyecto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<PathBuf>,
    pub kind: MediaKind,
    pub fingerprint: Fingerprint,
    pub info: MediaInfo,
    /// Carpeta de la biblioteca que lo contiene (`None` = raíz).
    #[serde(default)]
    pub bin_id: Option<Uuid>,
    #[serde(default)]
    pub favorite: bool,
    pub imported_at: DateTime<Utc>,
}

/// Metadatos obtenidos con FFprobe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// Nombre corto del contenedor según FFmpeg (`mov,mp4,m4a,3gp,3g2,mj2`, `matroska,webm`…).
    pub container: String,
    pub container_long: String,
    /// Duración en segundos; `None` en imágenes fijas.
    pub duration: Option<f64>,
    pub bit_rate: Option<u64>,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
    pub video_stream_count: u32,
    pub audio_stream_count: u32,
    pub creation_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub codec: String,
    pub codec_long: String,
    pub profile: Option<String>,
    /// Tamaño codificado (antes de aplicar la rotación).
    pub width: u32,
    pub height: u32,
    pub pixel_format: Option<String>,
    pub bit_depth: Option<u32>,
    /// Frecuencia media (`avg_frame_rate`).
    pub frame_rate: Option<Rational>,
    /// Frecuencia nominal del flujo (`r_frame_rate`).
    pub nominal_frame_rate: Option<Rational>,
    /// `true` si los fotogramas no llegan a intervalos regulares (típico de móviles).
    pub variable_frame_rate: bool,
    pub frame_count: Option<u64>,
    /// Rotación que debe aplicarse al mostrar (0, 90, 180, 270).
    pub rotation: i32,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub hdr: bool,
    pub bit_rate: Option<u64>,
}

impl VideoInfo {
    /// Tamaño tal y como se ve en pantalla, teniendo en cuenta la rotación.
    pub fn display_size(&self) -> (u32, u32) {
        if self.rotation.rem_euclid(180) == 90 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub codec: String,
    pub codec_long: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub bit_rate: Option<u64>,
}

/// Estado en tiempo de ejecución de un medio (no se guarda en el proyecto).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaRuntime {
    /// `false` si el archivo original no está en su ruta.
    pub online: bool,
    /// `true` si el archivo existe pero su tamaño ya no coincide con la huella.
    pub changed: bool,
    pub preview: PreviewSupport,
    pub thumbnail: Option<PathBuf>,
    pub waveform: Option<PathBuf>,
    pub proxy: Option<PathBuf>,
    /// Tira de fotogramas para los clips de la línea de tiempo.
    pub filmstrip: Option<PathBuf>,
}
