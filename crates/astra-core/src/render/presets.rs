//! Formatos de exportación, elección de codificador y parámetros de FFmpeg.

use crate::ffmpeg::EncoderCatalog;
use crate::rational::Rational;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    /// MP4 con H.264 y AAC: el más compatible (redes sociales, móviles, TV).
    Mp4H264,
    /// MP4 con H.265/HEVC y AAC: la mitad de tamaño con la misma calidad.
    Mp4Hevc,
    /// WebM con VP9 y Opus: abierto, ideal para la web.
    WebmVp9,
    /// MOV con Apple ProRes 422 y PCM: para seguir editando o entregar a posproducción.
    MovProres,
    /// Solo audio, AAC en M4A.
    M4a,
    /// Solo audio, MP3.
    Mp3,
    /// Solo audio sin compresión.
    Wav,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    High,
    Balanced,
    Small,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 7] = [
        ExportFormat::Mp4H264,
        ExportFormat::Mp4Hevc,
        ExportFormat::WebmVp9,
        ExportFormat::MovProres,
        ExportFormat::M4a,
        ExportFormat::Mp3,
        ExportFormat::Wav,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Mp4H264 | ExportFormat::Mp4Hevc => "mp4",
            ExportFormat::WebmVp9 => "webm",
            ExportFormat::MovProres => "mov",
            ExportFormat::M4a => "m4a",
            ExportFormat::Mp3 => "mp3",
            ExportFormat::Wav => "wav",
        }
    }

    pub fn has_video(self) -> bool {
        matches!(self, ExportFormat::Mp4H264 | ExportFormat::Mp4Hevc | ExportFormat::WebmVp9 | ExportFormat::MovProres)
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Mp4H264 => "MP4 (H.264)",
            ExportFormat::Mp4Hevc => "MP4 (H.265/HEVC)",
            ExportFormat::WebmVp9 => "WebM (VP9)",
            ExportFormat::MovProres => "MOV (ProRes 422)",
            ExportFormat::M4a => "M4A (AAC)",
            ExportFormat::Mp3 => "MP3",
            ExportFormat::Wav => "WAV",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ExportFormat::Mp4H264 => "El más compatible: redes sociales, móviles y televisores.",
            ExportFormat::Mp4Hevc => "Archivos más pequeños con la misma calidad. Necesita un equipo o reproductor reciente.",
            ExportFormat::WebmVp9 => "Formato abierto pensado para la web.",
            ExportFormat::MovProres => "Calidad de edición para seguir trabajando en otro programa. Archivos grandes.",
            ExportFormat::M4a => "Solo el audio, comprimido.",
            ExportFormat::Mp3 => "Solo el audio, compatible con cualquier reproductor.",
            ExportFormat::Wav => "Solo el audio, sin compresión.",
        }
    }

    /// Codificadores candidatos, por orden de preferencia: `(nombre, hardware)`.
    fn video_candidates(self) -> &'static [(&'static str, bool)] {
        match self {
            ExportFormat::Mp4H264 => &[
                ("h264_nvenc", true),
                ("h264_qsv", true),
                ("h264_amf", true),
                ("h264_mf", true),
                ("libx264", false),
                ("libopenh264", false),
            ],
            ExportFormat::Mp4Hevc => &[("hevc_nvenc", true), ("hevc_qsv", true), ("hevc_amf", true), ("hevc_mf", true), ("libx265", false)],
            ExportFormat::WebmVp9 => &[("libvpx-vp9", false)],
            ExportFormat::MovProres => &[("prores_ks", false)],
            _ => &[],
        }
    }

    fn audio_encoder(self) -> &'static str {
        match self {
            ExportFormat::Mp4H264 | ExportFormat::Mp4Hevc | ExportFormat::M4a => "aac",
            ExportFormat::WebmVp9 => "libopus",
            ExportFormat::MovProres | ExportFormat::Wav => "pcm_s16le",
            ExportFormat::Mp3 => "libmp3lame",
        }
    }
}

/// Codificadores que FFmpeg siempre trae (no aparecen en la lista que se filtra).
fn always_available(name: &str) -> bool {
    matches!(name, "pcm_s16le" | "aac")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderChoice {
    pub name: String,
    pub hardware: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOption {
    pub format: ExportFormat,
    pub label: String,
    pub description: String,
    pub extension: String,
    pub video: bool,
    /// Codificadores de vídeo utilizables en este equipo (vacío en formatos de audio).
    pub encoders: Vec<EncoderChoice>,
    /// `false` si este equipo no puede exportar en este formato.
    pub available: bool,
}

pub fn encoder_label(name: &str) -> String {
    match name {
        n if n.ends_with("_nvenc") => "NVIDIA NVENC".into(),
        n if n.ends_with("_qsv") => "Intel Quick Sync".into(),
        n if n.ends_with("_amf") => "AMD AMF".into(),
        n if n.ends_with("_mf") => "Windows Media Foundation".into(),
        "libx264" => "x264 (software)".into(),
        "libx265" => "x265 (software)".into(),
        "libopenh264" => "OpenH264 (software)".into(),
        "libvpx-vp9" => "libvpx (software)".into(),
        "prores_ks" => "ProRes (software)".into(),
        other => other.into(),
    }
}

fn usable(catalog: &EncoderCatalog, name: &str, hardware: bool) -> bool {
    if hardware {
        catalog.working_hardware.iter().any(|w| w == name)
    } else {
        always_available(name) || catalog.available.iter().any(|a| a == name)
    }
}

/// Formatos y codificadores disponibles en este equipo.
pub fn export_options(catalog: &EncoderCatalog) -> Vec<ExportOption> {
    ExportFormat::ALL
        .iter()
        .map(|&format| {
            let encoders: Vec<EncoderChoice> = format
                .video_candidates()
                .iter()
                .filter(|(n, hw)| usable(catalog, n, *hw))
                .map(|(n, hw)| EncoderChoice { name: n.to_string(), hardware: *hw, label: encoder_label(n) })
                .collect();
            let audio_ok = usable(catalog, format.audio_encoder(), false);
            let available = audio_ok && (!format.has_video() || !encoders.is_empty());
            ExportOption {
                format,
                label: format.label().into(),
                description: format.description().into(),
                extension: format.extension().into(),
                video: format.has_video(),
                encoders,
                available,
            }
        })
        .collect()
}

/// Elige el codificador de vídeo: el pedido si es válido; si no, el primero
/// por hardware (si se prefiere) o el primero por software.
pub fn choose_video_encoder(format: ExportFormat, requested: Option<&str>, prefer_hardware: bool, catalog: &EncoderCatalog) -> Option<String> {
    let candidates: Vec<(&str, bool)> = format.video_candidates().iter().copied().filter(|(n, hw)| usable(catalog, n, *hw)).collect();
    if let Some(r) = requested {
        if candidates.iter().any(|(n, _)| *n == r) {
            return Some(r.to_string());
        }
    }
    candidates
        .iter()
        .find(|(_, hw)| *hw == prefer_hardware)
        .or_else(|| candidates.first())
        .map(|(n, _)| n.to_string())
}

/// Bits por segundo de vídeo según resolución, frecuencia y calidad.
pub fn video_bitrate(format: ExportFormat, width: u32, height: u32, fps: f64, quality: Quality) -> u64 {
    let bpp = match quality {
        Quality::High => 0.12,
        Quality::Balanced => 0.07,
        Quality::Small => 0.04,
    };
    let codec = match format {
        ExportFormat::Mp4Hevc => 0.6,
        ExportFormat::WebmVp9 => 0.7,
        _ => 1.0,
    };
    let bits = width as f64 * height as f64 * fps.clamp(1.0, 240.0) * bpp * codec;
    (bits.round() as u64).max(250_000)
}

pub fn audio_bitrate(format: ExportFormat, quality: Quality, sample_rate: u32, channels: u32) -> u64 {
    match format {
        ExportFormat::MovProres | ExportFormat::Wav => sample_rate as u64 * channels as u64 * 16,
        ExportFormat::Mp3 => match quality {
            Quality::High => 320_000,
            Quality::Balanced => 192_000,
            Quality::Small => 128_000,
        },
        _ => match quality {
            Quality::High => 256_000,
            Quality::Balanced => 192_000,
            Quality::Small => 128_000,
        },
    }
}

/// Bits por segundo aproximados de ProRes 422 (perfil normal) a 1080p30 ≈ 147 Mb/s.
fn prores_bitrate(width: u32, height: u32, fps: f64, quality: Quality) -> u64 {
    let base = 147_000_000.0 * (width as f64 * height as f64 / (1920.0 * 1080.0)) * (fps / 29.97);
    let k = match quality {
        Quality::High => 1.5,
        Quality::Balanced => 1.0,
        Quality::Small => 0.7,
    };
    (base * k) as u64
}

/// Forma del archivo de salida (para estimar su tamaño).
#[derive(Debug, Clone, Copy)]
pub struct OutputShape {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub sample_rate: u32,
    pub channels: u32,
}

/// Tamaño estimado del archivo, en bytes.
pub fn estimate_bytes(format: ExportFormat, quality: Quality, shape: OutputShape, seconds: f64) -> u64 {
    let OutputShape { width, height, fps, sample_rate, channels } = shape;
    let v = if !format.has_video() {
        0
    } else if format == ExportFormat::MovProres {
        prores_bitrate(width, height, fps, quality)
    } else {
        video_bitrate(format, width, height, fps, quality)
    };
    let a = audio_bitrate(format, quality, sample_rate, channels);
    (((v + a) as f64 * seconds) / 8.0 * 1.02) as u64 + 64 * 1024
}

/// Parámetros de FFmpeg del flujo de vídeo (códec, calidad y formato de píxel).
pub fn video_args(format: ExportFormat, encoder: &str, width: u32, height: u32, rate: Rational, quality: Quality) -> Vec<String> {
    let fps = rate.as_f64();
    let b = video_bitrate(format, width, height, fps, quality);
    let kb = |bits: u64| format!("{}k", bits / 1000);
    let mut a: Vec<String> = vec!["-c:v".into(), encoder.into()];
    let push = |a: &mut Vec<String>, items: &[&str]| a.extend(items.iter().map(|s| s.to_string()));
    let hardware = encoder.ends_with("_nvenc") || encoder.ends_with("_qsv") || encoder.ends_with("_amf") || encoder.ends_with("_mf");
    let gop = (fps * 2.0).round().max(1.0) as u32;
    match encoder {
        "libx264" | "libx265" => {
            let crf = match (encoder, quality) {
                ("libx264", Quality::High) => "18",
                ("libx264", Quality::Balanced) => "21",
                ("libx264", Quality::Small) => "25",
                (_, Quality::High) => "20",
                (_, Quality::Balanced) => "24",
                (_, Quality::Small) => "28",
            };
            push(&mut a, &["-preset", "medium", "-crf", crf, "-maxrate", &kb(b * 2), "-bufsize", &kb(b * 4)]);
        }
        "libvpx-vp9" => {
            push(&mut a, &["-b:v", &kb(b), "-maxrate", &kb(b * 3 / 2), "-deadline", "good", "-cpu-used", "3", "-row-mt", "1", "-tile-columns", "2"]);
        }
        "prores_ks" => {
            let profile = match quality {
                Quality::High => "3",
                Quality::Balanced => "2",
                Quality::Small => "1",
            };
            push(&mut a, &["-profile:v", profile, "-vendor", "apl0"]);
        }
        e if e.ends_with("_nvenc") => {
            push(&mut a, &["-preset", "p5", "-rc", "vbr", "-b:v", &kb(b), "-maxrate", &kb(b * 3 / 2), "-bufsize", &kb(b * 2)]);
        }
        e if e.ends_with("_qsv") => {
            push(&mut a, &["-preset", "medium", "-b:v", &kb(b), "-maxrate", &kb(b * 3 / 2)]);
        }
        e if e.ends_with("_amf") => {
            push(&mut a, &["-quality", "balanced", "-rc", "vbr_peak", "-b:v", &kb(b), "-maxrate", &kb(b * 3 / 2)]);
        }
        _ => {
            // Media Foundation, OpenH264 y otros: tasa de bits objetivo.
            push(&mut a, &["-b:v", &kb(b), "-maxrate", &kb(b * 3 / 2), "-bufsize", &kb(b * 2)]);
        }
    }
    if format != ExportFormat::MovProres {
        push(&mut a, &["-g", &gop.to_string()]);
    }
    if format == ExportFormat::Mp4Hevc {
        push(&mut a, &["-tag:v", "hvc1"]);
    }
    let pix = if format == ExportFormat::MovProres {
        "yuv422p10le"
    } else if hardware && (encoder.ends_with("_qsv") || encoder.ends_with("_mf")) {
        "nv12"
    } else {
        "yuv420p"
    };
    // RGB → YUV con la matriz BT.709 y rango limitado, etiquetado como tal.
    push(
        &mut a,
        &[
            "-vf",
            &format!("scale=out_color_matrix=bt709:out_range=tv,format={pix}"),
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ],
    );
    a
}

/// Frecuencia y canales que admite el codificador de audio del formato
/// (Opus solo trabaja a 48 kHz; MP3 llega a 48 kHz y estéreo).
pub fn audio_shape(format: ExportFormat, sample_rate: u32, channels: u32) -> (u32, u32) {
    match format.audio_encoder() {
        "libopus" => (48_000, channels.clamp(1, 8)),
        "libmp3lame" => (sample_rate.min(48_000), channels.clamp(1, 2)),
        _ => (sample_rate, channels),
    }
}

pub fn audio_args(format: ExportFormat, quality: Quality, sample_rate: u32, channels: u32) -> Vec<String> {
    let enc = format.audio_encoder();
    let (sample_rate, channels) = audio_shape(format, sample_rate, channels);
    let mut a: Vec<String> = vec!["-c:a".into(), enc.into()];
    if !matches!(enc, "pcm_s16le") {
        a.push("-b:a".into());
        a.push(format!("{}k", audio_bitrate(format, quality, sample_rate, channels) / 1000));
    }
    if enc == "libopus" && channels > 2 {
        // Más de dos canales en Opus necesitan la familia de mapeo de Vorbis (5.1, 7.1…).
        a.extend(["-mapping_family".to_string(), "1".to_string()]);
    }
    a.extend(["-ar".to_string(), sample_rate.to_string(), "-ac".to_string(), channels.to_string()]);
    a
}

pub fn container_args(format: ExportFormat) -> Vec<String> {
    match format {
        ExportFormat::Mp4H264 | ExportFormat::Mp4Hevc | ExportFormat::MovProres | ExportFormat::M4a => {
            vec!["-movflags".into(), "+faststart".into()]
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_shape_fits_each_encoder() {
        assert_eq!(audio_shape(ExportFormat::WebmVp9, 44_100, 2), (48_000, 2));
        assert_eq!(audio_shape(ExportFormat::Mp3, 96_000, 6), (48_000, 2));
        assert_eq!(audio_shape(ExportFormat::Mp4H264, 44_100, 6), (44_100, 6));
        let args = audio_args(ExportFormat::WebmVp9, Quality::High, 44_100, 4);
        assert!(args.windows(2).any(|w| w == ["-mapping_family", "1"]) && args.windows(2).any(|w| w == ["-ar", "48000"]));
    }

    fn catalog(sw: &[&str], hw: &[&str]) -> EncoderCatalog {
        EncoderCatalog {
            available: sw.iter().chain(hw.iter()).map(|s| s.to_string()).collect(),
            working_hardware: hw.iter().map(|s| s.to_string()).collect(),
            proxy: None,
        }
    }

    #[test]
    fn options_reflect_what_this_machine_can_encode() {
        let c = catalog(&["libopenh264", "libvpx-vp9", "libopus"], &["h264_nvenc"]);
        let opts = export_options(&c);
        let get = |f| opts.iter().find(|o| o.format == f).unwrap();
        assert!(get(ExportFormat::Mp4H264).available);
        assert_eq!(get(ExportFormat::Mp4H264).encoders.len(), 2);
        assert!(!get(ExportFormat::Mp4Hevc).available, "sin codificador HEVC");
        assert!(get(ExportFormat::WebmVp9).available);
        assert!(!get(ExportFormat::MovProres).available);
        assert!(get(ExportFormat::Wav).available);
        assert!(!get(ExportFormat::Mp3).available, "sin libmp3lame");
    }

    #[test]
    fn encoder_choice_respects_preference_and_request() {
        let c = catalog(&["libopenh264"], &["h264_qsv"]);
        assert_eq!(choose_video_encoder(ExportFormat::Mp4H264, None, true, &c).as_deref(), Some("h264_qsv"));
        assert_eq!(choose_video_encoder(ExportFormat::Mp4H264, None, false, &c).as_deref(), Some("libopenh264"));
        assert_eq!(choose_video_encoder(ExportFormat::Mp4H264, Some("libopenh264"), true, &c).as_deref(), Some("libopenh264"));
        // Un codificador pedido que no funciona aquí se sustituye.
        assert_eq!(choose_video_encoder(ExportFormat::Mp4H264, Some("h264_nvenc"), true, &c).as_deref(), Some("h264_qsv"));
        assert_eq!(choose_video_encoder(ExportFormat::Mp4Hevc, None, true, &c), None);
    }

    #[test]
    fn bitrates_scale_with_resolution_and_quality() {
        let hd = video_bitrate(ExportFormat::Mp4H264, 1920, 1080, 30.0, Quality::Balanced);
        assert!((4_000_000..5_000_000).contains(&hd), "{hd}");
        assert!(video_bitrate(ExportFormat::Mp4H264, 3840, 2160, 30.0, Quality::Balanced) > hd * 3);
        assert!(video_bitrate(ExportFormat::Mp4Hevc, 1920, 1080, 30.0, Quality::Balanced) < hd);
        let shape = OutputShape { width: 1920, height: 1080, fps: 30.0, sample_rate: 48000, channels: 2 };
        let est = estimate_bytes(ExportFormat::Mp4H264, Quality::Balanced, shape, 60.0);
        assert!((30_000_000..40_000_000).contains(&est), "{est}");
    }

    #[test]
    fn video_args_tag_bt709_and_pick_pixel_format() {
        let a = video_args(ExportFormat::Mp4H264, "h264_qsv", 1920, 1080, Rational::integer(30), Quality::High);
        assert!(a.iter().any(|s| s.contains("format=nv12")));
        assert!(a.windows(2).any(|w| w[0] == "-colorspace" && w[1] == "bt709"));
        let p = video_args(ExportFormat::MovProres, "prores_ks", 1920, 1080, Rational::integer(25), Quality::Balanced);
        assert!(p.iter().any(|s| s.contains("yuv422p10le")));
    }
}
