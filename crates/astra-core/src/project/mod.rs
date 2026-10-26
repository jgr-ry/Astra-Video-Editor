//! Modelo del proyecto y su formato en disco (`.astra`).

pub mod format;
pub mod templates;

use crate::media::{Fingerprint, MediaItem};
use std::path::PathBuf;
use crate::rational::Rational;
use crate::timeline::Timeline;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use format::{CURRENT_FORMAT_VERSION, FORMAT_ID, PROJECT_EXTENSION};

/// Un proyecto de Astra. Es la única fuente de verdad de lo que el usuario ha
/// construido; todo lo demás (miniaturas, proxies…) se puede regenerar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// Identificador del formato (`"astra-project"`), para reconocer el archivo.
    pub format: String,
    pub format_version: u32,
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    /// Versión de Astra que guardó el archivo por última vez.
    pub app_version: String,
    pub settings: ProjectSettings,
    #[serde(default)]
    pub media: Vec<MediaItem>,
    #[serde(default)]
    pub bins: Vec<Bin>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// LUT 3D importadas (archivos `.cube`), que los clips usan por su id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub luts: Vec<LutItem>,
    /// Secuencia de edición (formato 2 en adelante).
    #[serde(default = "Timeline::with_default_tracks")]
    pub timeline: Timeline,
}

/// Configuración de la secuencia del proyecto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettings {
    pub width: u32,
    pub height: u32,
    pub frame_rate: Rational,
    pub sample_rate: u32,
    pub audio_channels: u16,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            frame_rate: Rational::integer(30),
            sample_rate: 48_000,
            audio_channels: 2,
        }
    }
}

impl ProjectSettings {
    /// Valida los valores introducidos por el usuario.
    pub fn validate(&self) -> crate::Result<()> {
        let bad = |m: &str| Err(crate::AstraError::InvalidInput(m.to_string()));
        if !(16..=16_384).contains(&self.width) || !(16..=16_384).contains(&self.height) {
            return bad("La resolución debe estar entre 16 y 16384 píxeles.");
        }
        if self.width % 2 != 0 || self.height % 2 != 0 {
            return bad("El ancho y el alto deben ser números pares (requisito de los códecs de vídeo).");
        }
        let fps = self.frame_rate.as_f64();
        if !self.frame_rate.is_positive() || !(1.0..=240.0).contains(&fps) {
            return bad("La frecuencia de fotogramas debe estar entre 1 y 240.");
        }
        if ![32_000, 44_100, 48_000, 88_200, 96_000].contains(&self.sample_rate) {
            return bad("Frecuencia de muestreo no admitida.");
        }
        if !(1..=8).contains(&self.audio_channels) {
            return bad("El número de canales de audio debe estar entre 1 y 8.");
        }
        Ok(())
    }
}

/// Carpeta de la biblioteca multimedia (puede anidarse).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bin {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

/// Colección: agrupación libre de medios. Un medio puede estar en varias.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub media_ids: Vec<Uuid>,
}

/// Una LUT 3D importada. Como con los medios, el proyecto solo guarda dónde está.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LutItem {
    pub id: Uuid,
    pub name: String,
    pub path: PathBuf,
    /// Ruta relativa a la carpeta del proyecto en el último guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<PathBuf>,
    pub fingerprint: Fingerprint,
}

impl Project {
    pub fn new(name: impl Into<String>, settings: ProjectSettings) -> Self {
        let now = Utc::now();
        Self {
            format: FORMAT_ID.to_string(),
            format_version: CURRENT_FORMAT_VERSION,
            id: Uuid::new_v4(),
            name: name.into(),
            created_at: now,
            modified_at: now,
            app_version: crate::APP_VERSION.to_string(),
            settings,
            media: Vec::new(),
            bins: Vec::new(),
            collections: Vec::new(),
            luts: Vec::new(),
            timeline: Timeline::with_default_tracks(),
        }
    }

    pub fn media(&self, id: Uuid) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }

    pub fn media_mut(&mut self, id: Uuid) -> Option<&mut MediaItem> {
        self.media.iter_mut().find(|m| m.id == id)
    }

    pub fn bin(&self, id: Uuid) -> Option<&Bin> {
        self.bins.iter().find(|b| b.id == id)
    }

    /// `true` si `ancestor` es `id` o uno de sus antecesores (para evitar ciclos al mover carpetas).
    pub fn bin_is_within(&self, id: Uuid, ancestor: Uuid) -> bool {
        let mut current = Some(id);
        let mut guard = 0;
        while let Some(c) = current {
            if c == ancestor {
                return true;
            }
            current = self.bin(c).and_then(|b| b.parent_id);
            guard += 1;
            if guard > 1000 {
                return true; // estructura corrupta: tratar como ciclo
            }
        }
        false
    }

    /// Corrige referencias inconsistentes que pueda traer un archivo editado a mano
    /// o dañado: carpetas inexistentes, ciclos, colecciones con medios borrados.
    pub fn repair(&mut self) -> Vec<String> {
        let mut notes = Vec::new();
        let bin_ids: std::collections::HashSet<Uuid> = self.bins.iter().map(|b| b.id).collect();

        for i in 0..self.bins.len() {
            if let Some(parent) = self.bins[i].parent_id {
                let id = self.bins[i].id;
                if !bin_ids.contains(&parent) || self.bin_is_within(parent, id) {
                    self.bins[i].parent_id = None;
                    notes.push(format!("La carpeta «{}» tenía una carpeta superior inválida.", self.bins[i].name));
                }
            }
        }
        for m in &mut self.media {
            if m.bin_id.is_some_and(|b| !bin_ids.contains(&b)) {
                m.bin_id = None;
                notes.push(format!("«{}» estaba en una carpeta inexistente.", m.name));
            }
        }
        let media_ids: std::collections::HashSet<Uuid> = self.media.iter().map(|m| m.id).collect();
        for t in &mut self.timeline.tracks {
            let before = t.clips.len();
            t.clips.retain(|c| c.media_id().is_none_or(|m| media_ids.contains(&m)));
            if t.clips.len() != before {
                notes.push(format!("La pista «{}» tenía clips de medios que ya no están en el proyecto.", t.name));
            }
        }
        if !self.timeline.tracks.iter().any(|t| t.kind == crate::timeline::TrackKind::Video) {
            self.timeline.tracks.insert(0, crate::timeline::Track::new(crate::timeline::TrackKind::Video, "Vídeo 1"));
            notes.push("Faltaba la pista de vídeo principal.".into());
        }
        self.timeline.normalize();
        for c in &mut self.collections {
            let before = c.media_ids.len();
            c.media_ids.retain(|id| media_ids.contains(id));
            let mut seen = std::collections::HashSet::new();
            c.media_ids.retain(|id| seen.insert(*id));
            if c.media_ids.len() != before {
                notes.push(format!("La colección «{}» tenía referencias inválidas.", c.name));
            }
        }
        notes
    }
}
