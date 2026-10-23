//! Análisis de archivos con FFprobe.

use super::{scan, AudioInfo, MediaInfo, MediaKind, VideoInfo};
use crate::cancel::CancelToken;
use crate::ffmpeg::{self, FfmpegTools};
use crate::rational::Rational;
use crate::{AstraError, Result};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Resultado del análisis de un archivo.
#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub kind: MediaKind,
    pub info: MediaInfo,
}

/// Analiza un archivo. Devuelve `UnsupportedMedia` si FFprobe no reconoce
/// ningún flujo de vídeo o audio utilizable (archivo dañado, formato desconocido…).
pub fn probe(tools: &FfmpegTools, path: &Path, cancel: &CancelToken) -> Result<ProbeResult> {
    if !path.is_file() {
        return Err(AstraError::NotFound(path.to_path_buf()));
    }
    let mut cmd = tools.ffprobe_cmd();
    cmd.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path);
    let out = ffmpeg::run(&mut cmd, cancel, PROBE_TIMEOUT).map_err(|e| match e {
        AstraError::Ffmpeg(msg) => AstraError::UnsupportedMedia(msg),
        other => other,
    })?;
    let json: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| AstraError::UnsupportedMedia(format!("respuesta de FFprobe ilegible: {e}")))?;

    let mut result = parse_probe_json(&json, path)?;

    if let (MediaKind::Video, Some(video)) = (result.kind, result.info.video.as_mut()) {
        match detect_variable_frame_rate(tools, path, cancel) {
            Ok(vfr) => video.variable_frame_rate = vfr,
            Err(AstraError::Cancelled) => return Err(AstraError::Cancelled),
            Err(e) => log::warn!("No se pudo comprobar la frecuencia variable de {}: {e}", path.display()),
        }
    }
    Ok(result)
}

/// Convierte la salida JSON de FFprobe en el modelo de Astra.
pub fn parse_probe_json(json: &Value, path: &Path) -> Result<ProbeResult> {
    let format = &json["format"];
    let streams = json["streams"].as_array().cloned().unwrap_or_default();

    let is_attached_pic = |s: &Value| s["disposition"]["attached_pic"].as_i64() == Some(1);
    let video_streams: Vec<&Value> = streams
        .iter()
        .filter(|s| s["codec_type"] == "video" && !is_attached_pic(s))
        .collect();
    let audio_streams: Vec<&Value> = streams.iter().filter(|s| s["codec_type"] == "audio").collect();

    if video_streams.is_empty() && audio_streams.is_empty() {
        return Err(AstraError::UnsupportedMedia(
            "el archivo no contiene pistas de vídeo ni de audio".into(),
        ));
    }

    let container = str_of(format, "format_name").unwrap_or_default();
    let is_image_container = container == "image2" || container.ends_with("_pipe");
    let kind = if video_streams.is_empty() {
        MediaKind::Audio
    } else if is_image_container || (scan::is_image_extension(path) && container != "gif") {
        MediaKind::Image
    } else {
        MediaKind::Video
    };

    let video = video_streams.first().map(|s| parse_video_stream(s));
    let audio = audio_streams.first().map(|s| parse_audio_stream(s));

    let duration = if kind == MediaKind::Image {
        None
    } else {
        f64_of(format, "duration")
            .or_else(|| video_streams.first().and_then(|s| f64_of(s, "duration")))
            .or_else(|| audio_streams.first().and_then(|s| f64_of(s, "duration")))
            .filter(|d| d.is_finite() && *d > 0.0)
    };
    if kind != MediaKind::Image && duration.is_none() {
        return Err(AstraError::UnsupportedMedia(
            "no se pudo determinar la duración (¿archivo incompleto o dañado?)".into(),
        ));
    }

    let info = MediaInfo {
        container: container.clone(),
        container_long: str_of(format, "format_long_name").unwrap_or_default(),
        duration,
        bit_rate: u64_of(format, "bit_rate"),
        video,
        audio,
        video_stream_count: video_streams.len() as u32,
        audio_stream_count: audio_streams.len() as u32,
        creation_time: format["tags"]["creation_time"].as_str().map(str::to_string),
    };
    Ok(ProbeResult { kind, info })
}

fn parse_video_stream(s: &Value) -> VideoInfo {
    let pixel_format = str_of(s, "pix_fmt");
    let bit_depth = u64_of(s, "bits_per_raw_sample")
        .map(|b| b as u32)
        .or_else(|| pixel_format.as_deref().map(bit_depth_from_pix_fmt));
    let color_transfer = str_of(s, "color_transfer");
    let hdr = matches!(color_transfer.as_deref(), Some("smpte2084" | "arib-std-b67"));

    VideoInfo {
        codec: str_of(s, "codec_name").unwrap_or_else(|| "desconocido".into()),
        codec_long: str_of(s, "codec_long_name").unwrap_or_default(),
        profile: str_of(s, "profile"),
        width: s["width"].as_u64().unwrap_or(0) as u32,
        height: s["height"].as_u64().unwrap_or(0) as u32,
        pixel_format,
        bit_depth,
        frame_rate: str_of(s, "avg_frame_rate").and_then(|r| Rational::parse(&r)),
        nominal_frame_rate: str_of(s, "r_frame_rate").and_then(|r| Rational::parse(&r)),
        variable_frame_rate: false,
        frame_count: u64_of(s, "nb_frames"),
        rotation: rotation_of(s),
        color_space: str_of(s, "color_space"),
        color_transfer,
        color_primaries: str_of(s, "color_primaries"),
        hdr,
        bit_rate: u64_of(s, "bit_rate"),
    }
}

fn parse_audio_stream(s: &Value) -> AudioInfo {
    AudioInfo {
        codec: str_of(s, "codec_name").unwrap_or_else(|| "desconocido".into()),
        codec_long: str_of(s, "codec_long_name").unwrap_or_default(),
        sample_rate: u64_of(s, "sample_rate").map(|v| v as u32),
        channels: s["channels"].as_u64().map(|v| v as u32),
        channel_layout: str_of(s, "channel_layout"),
        bit_rate: u64_of(s, "bit_rate"),
    }
}

/// Rotación de visualización. FFmpeg ≥ 5 la expone en la matriz de
/// visualización (`side_data_list`); versiones anteriores, en `tags.rotate`.
fn rotation_of(s: &Value) -> i32 {
    let from_side_data = s["side_data_list"].as_array().and_then(|list| {
        list.iter().find_map(|sd| sd["rotation"].as_f64().or_else(|| sd["rotation"].as_str()?.parse().ok()))
    });
    let from_tag = s["tags"]["rotate"].as_str().and_then(|r| r.parse::<f64>().ok());
    // La matriz indica el giro antihorario; lo normalizamos a giro horario 0–270.
    match (from_side_data, from_tag) {
        (Some(deg), _) => normalize_rotation(-deg),
        (None, Some(deg)) => normalize_rotation(deg),
        _ => 0,
    }
}

fn normalize_rotation(deg: f64) -> i32 {
    let r = (deg.round() as i32).rem_euclid(360);
    // Redondea a múltiplos de 90.
    ((r + 45) / 90 * 90) % 360
}

fn bit_depth_from_pix_fmt(p: &str) -> u32 {
    if p.contains("12") {
        12
    } else if p.contains("10") {
        10
    } else if p.contains("16") {
        16
    } else {
        8
    }
}

fn str_of(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().filter(|s| !s.is_empty() && *s != "unknown").map(str::to_string)
}

fn f64_of(v: &Value, key: &str) -> Option<f64> {
    v[key].as_str().and_then(|s| s.parse().ok()).or_else(|| v[key].as_f64())
}

fn u64_of(v: &Value, key: &str) -> Option<u64> {
    v[key].as_str().and_then(|s| s.parse().ok()).or_else(|| v[key].as_u64())
}

/// Determina si el vídeo tiene frecuencia de fotogramas variable analizando las
/// marcas de tiempo de los paquetes de los primeros 30 segundos (sin decodificar).
pub fn detect_variable_frame_rate(tools: &FfmpegTools, path: &Path, cancel: &CancelToken) -> Result<bool> {
    let mut cmd = tools.ffprobe_cmd();
    cmd.args([
        "-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time",
        "-read_intervals", "%+30", "-of", "csv=p=0",
    ])
    .arg(path);
    let out = ffmpeg::run(&mut cmd, cancel, PROBE_TIMEOUT)?;
    let mut pts: Vec<f64> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().trim_end_matches(',').parse().ok())
        .collect();
    Ok(is_variable(&mut pts))
}

/// Con las marcas de tiempo (desordenadas, por los fotogramas B) decide si los
/// intervalos varían más de un 10 % respecto a la mediana en más del 2 % de los casos.
pub fn is_variable(pts: &mut [f64]) -> bool {
    if pts.len() < 10 {
        return false;
    }
    pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut deltas: Vec<f64> = pts.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 1e-6).collect();
    if deltas.len() < 8 {
        return false;
    }
    let mut sorted = deltas.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2];
    deltas.retain(|d| ((d - median) / median).abs() > 0.10);
    deltas.len() as f64 / sorted.len() as f64 > 0.02
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_phone_video_with_rotation_and_cover_art_ignored() {
        let j = json!({
            "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "12.5", "bit_rate": "8000000",
                       "tags": {"creation_time": "2026-01-01T10:00:00.000000Z"}},
            "streams": [
                {"codec_type": "video", "codec_name": "hevc", "width": 1920, "height": 1080,
                 "pix_fmt": "yuv420p10le", "avg_frame_rate": "30000/1001", "r_frame_rate": "30/1",
                 "color_transfer": "arib-std-b67",
                 "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}]},
                {"codec_type": "audio", "codec_name": "aac", "sample_rate": "48000", "channels": 2},
                {"codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}
            ]
        });
        let r = parse_probe_json(&j, Path::new("clip.mov")).unwrap();
        assert_eq!(r.kind, MediaKind::Video);
        let v = r.info.video.unwrap();
        assert_eq!(v.rotation, 90);
        assert_eq!(v.display_size(), (1080, 1920));
        assert_eq!(v.bit_depth, Some(10));
        assert!(v.hdr);
        assert_eq!(v.frame_rate, Rational::new(30000, 1001));
        assert_eq!(r.info.video_stream_count, 1);
        assert_eq!(r.info.duration, Some(12.5));
        assert_eq!(r.info.audio.unwrap().sample_rate, Some(48000));
    }

    #[test]
    fn mp3_with_cover_is_audio_and_png_is_image() {
        let mp3 = json!({
            "format": {"format_name": "mp3", "duration": "180.0"},
            "streams": [
                {"codec_type": "audio", "codec_name": "mp3"},
                {"codec_type": "video", "codec_name": "png", "disposition": {"attached_pic": 1}}
            ]
        });
        assert_eq!(parse_probe_json(&mp3, Path::new("s.mp3")).unwrap().kind, MediaKind::Audio);
        let png = json!({
            "format": {"format_name": "png_pipe"},
            "streams": [{"codec_type": "video", "codec_name": "png", "width": 10, "height": 10}]
        });
        let r = parse_probe_json(&png, Path::new("p.png")).unwrap();
        assert_eq!(r.kind, MediaKind::Image);
        assert_eq!(r.info.duration, None);
    }

    #[test]
    fn rejects_files_without_streams_or_duration() {
        let empty = json!({"format": {"format_name": "mov,mp4"}, "streams": []});
        assert!(matches!(parse_probe_json(&empty, Path::new("x.mp4")), Err(AstraError::UnsupportedMedia(_))));
        let no_dur = json!({"format": {"format_name": "mov,mp4"},
                            "streams": [{"codec_type": "video", "codec_name": "h264"}]});
        assert!(matches!(parse_probe_json(&no_dur, Path::new("x.mp4")), Err(AstraError::UnsupportedMedia(_))));
    }

    #[test]
    fn vfr_heuristic() {
        let mut constant: Vec<f64> = (0..300).map(|i| i as f64 / 30.0).collect();
        constant.reverse();
        assert!(!is_variable(&mut constant));
        let mut variable: Vec<f64> = (0..150).map(|i| i as f64 / 30.0).collect();
        variable.extend((0..150).map(|i| 5.0 + i as f64 / 24.0));
        assert!(is_variable(&mut variable));
    }

    #[test]
    fn rotation_normalization() {
        assert_eq!(normalize_rotation(90.0), 90);
        assert_eq!(normalize_rotation(-90.0), 270);
        assert_eq!(normalize_rotation(180.0), 180);
        assert_eq!(normalize_rotation(-180.0), 180);
        assert_eq!(normalize_rotation(359.0), 0);
    }
}
