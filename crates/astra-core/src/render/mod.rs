//! Exportación de la línea de tiempo a un archivo de vídeo o audio.
//!
//! - [`plan`]: qué se ve y qué suena en cada fotograma (mismas reglas que la vista previa).
//! - [`compose`]: mezcla de capas en un lienzo RGBA.
//! - [`presets`]: formatos, codificadores disponibles y parámetros de FFmpeg.
//! - [`pipeline`]: la ejecución (decodificar, componer, codificar) con progreso y cancelación.

pub mod compose;
pub mod layer;
pub mod lut;
pub mod pipeline;
pub mod plan;
pub mod presets;
pub mod text;
pub mod voice;

use crate::ffmpeg::EncoderCatalog;
use crate::media::MediaItem;
use crate::project::Project;
use crate::{AstraError, Result};
use pipeline::ExportSpec;
use plan::{build_plan, FrameRange};
use presets::{choose_video_encoder, encoder_label, estimate_bytes, export_options, ExportFormat, OutputShape, Quality};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Lo que el usuario elige en el diálogo de exportación.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub path: PathBuf,
    pub format: ExportFormat,
    pub width: u32,
    pub height: u32,
    pub quality: Quality,
    /// Codificador de vídeo concreto; si falta, el mejor disponible.
    #[serde(default)]
    pub encoder: Option<String>,
    /// Preferir codificación por hardware.
    #[serde(default = "default_true")]
    pub hardware: bool,
    /// Solo un tramo de la línea de tiempo (entrada/salida).
    #[serde(default)]
    pub range: Option<FrameRange>,
}

fn default_true() -> bool {
    true
}

/// Comprobación previa: lo que se exportará y si es posible.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCheck {
    /// Mensaje que impide exportar, si lo hay.
    pub error: Option<String>,
    pub path: PathBuf,
    /// Ya hay un archivo ahí: la interfaz pregunta antes de reemplazarlo.
    pub exists: bool,
    pub frames: i64,
    pub duration_seconds: f64,
    pub estimated_bytes: u64,
    pub free_bytes: Option<u64>,
    pub encoder: Option<String>,
    pub encoder_label: Option<String>,
    pub hardware: bool,
}

/// Ruta final con la extensión del formato (se añade o se corrige).
pub fn normalized_output(path: &Path, format: ExportFormat) -> PathBuf {
    let ext = format.extension();
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case(ext) => path.to_path_buf(),
        // Otra extensión de medio conocida: se sustituye («clip.mov» → «clip.webm»).
        Some(e) if KNOWN_EXTENSIONS.iter().any(|k| e.eq_ignore_ascii_case(k)) => path.with_extension(ext),
        // Sin extensión, o un punto que forma parte del nombre («v1.2 final»): se añade.
        _ => {
            let mut p = path.as_os_str().to_owned();
            p.push(".");
            p.push(ext);
            PathBuf::from(p)
        }
    }
}

/// Ruta con extensión `.png`.
pub fn normalized_png(path: &Path) -> PathBuf {
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case("png") => path.to_path_buf(),
        _ => {
            let mut p = path.as_os_str().to_owned();
            p.push(".png");
            PathBuf::from(p)
        }
    }
}

const KNOWN_EXTENSIONS: &[&str] = &["mp4", "mov", "webm", "mkv", "m4v", "avi", "m4a", "mp3", "wav", "aac", "flac", "ogg"];

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Valida los ajustes y prepara la exportación. No toca el disco.
pub fn prepare(project: &Project, settings: &ExportSettings, catalog: &EncoderCatalog, work_dir: PathBuf, available: impl Fn(&MediaItem) -> bool) -> Result<(ExportSpec, ExportCheck)> {
    let invalid = |m: String| AstraError::InvalidInput(m);
    let format = settings.format;
    let option = export_options(catalog).into_iter().find(|o| o.format == format).expect("formato conocido");
    if !option.available {
        return Err(invalid(format!("Este equipo no puede exportar en {}: falta el codificador necesario en FFmpeg.", option.label)));
    }
    let output = normalized_output(&settings.path, format);
    if !output.is_absolute() {
        return Err(invalid("Elige una carpeta de destino para el archivo.".into()));
    }
    let parent = output.parent().filter(|p| p.is_dir()).ok_or_else(|| invalid("La carpeta de destino no existe.".into()))?;
    if output.is_dir() {
        return Err(invalid("Ya existe una carpeta con ese nombre.".into()));
    }
    if let Some(m) = project.media.iter().find(|m| same_file(&m.path, &output)) {
        return Err(invalid(format!("El destino es el archivo original de «{}». Astra nunca sobrescribe los originales: elige otro nombre.", m.name)));
    }

    let (mut width, mut height) = (settings.width, settings.height);
    if format.has_video() {
        if !(16..=8192).contains(&width) || !(16..=8192).contains(&height) {
            return Err(invalid("La resolución debe estar entre 16 y 8192 píxeles.".into()));
        }
        // H.264, HEVC y VP9 en 4:2:0 exigen dimensiones pares.
        width -= width % 2;
        height -= height % 2;
    }
    let plan = build_plan(project, settings.range, available)?;
    let encoder = if format.has_video() {
        Some(
            choose_video_encoder(format, settings.encoder.as_deref(), settings.hardware, catalog)
                .ok_or_else(|| invalid(format!("No hay ningún codificador para {} en este equipo.", option.label)))?,
        )
    } else {
        None
    };
    let s = &project.settings;
    let fps = s.frame_rate.as_f64();
    let seconds = plan.range.len() as f64 / fps;
    let shape = OutputShape { width, height, fps, sample_rate: s.sample_rate, channels: s.audio_channels.into() };
    let estimated = estimate_bytes(format, settings.quality, shape, seconds);
    let free = fs4::available_space(parent).ok();
    let mut error = None;
    if let Some(free) = free {
        // Margen para el archivo temporal de audio y el propio sistema.
        let audio_tmp = (seconds * s.sample_rate as f64 * f64::from(s.audio_channels) * 4.0) as u64;
        if free < estimated + audio_tmp + 64 * 1024 * 1024 {
            error = Some(format!(
                "No hay espacio suficiente en el disco de destino: hacen falta unos {} y quedan {}.",
                human_bytes(estimated + audio_tmp),
                human_bytes(free)
            ));
        }
    }
    let hardware = encoder.as_deref().is_some_and(|e| catalog.working_hardware.iter().any(|w| w == e));
    let check = ExportCheck {
        error,
        path: output.clone(),
        exists: output.is_file(),
        frames: plan.range.len(),
        duration_seconds: seconds,
        estimated_bytes: estimated,
        free_bytes: free,
        encoder: encoder.clone(),
        encoder_label: encoder.as_deref().map(encoder_label),
        hardware,
    };
    let spec = ExportSpec {
        plan,
        output,
        format,
        video_encoder: encoder,
        width,
        height,
        rate: s.frame_rate,
        sample_rate: s.sample_rate,
        channels: s.audio_channels.into(),
        quality: settings.quality,
        work_dir,
    };
    Ok((spec, check))
}

pub fn human_bytes(b: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{:.1} {}", v, units[i]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_extension_is_added_or_fixed() {
        assert_eq!(normalized_output(Path::new("/a/clip"), ExportFormat::Mp4H264), PathBuf::from("/a/clip.mp4"));
        assert_eq!(normalized_output(Path::new("/a/clip.MP4"), ExportFormat::Mp4H264), PathBuf::from("/a/clip.MP4"));
        assert_eq!(normalized_output(Path::new("/a/clip.mov"), ExportFormat::WebmVp9), PathBuf::from("/a/clip.webm"));
        assert_eq!(normalized_output(Path::new("/a/v1.2 final"), ExportFormat::Wav), PathBuf::from("/a/v1.2 final.wav"));
    }

    #[test]
    fn bytes_are_human_readable_in_spanish() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1,5 KB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3,0 GB");
    }
}
