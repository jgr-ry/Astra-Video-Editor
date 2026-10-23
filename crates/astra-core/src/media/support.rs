//! ¿Puede la vista previa reproducir este archivo directamente?
//!
//! La previsualización de la fase 1 usa el reproductor de WebView2 (Chromium).
//! Este módulo decide, a partir de los metadatos, si un medio se puede
//! reproducir tal cual o si necesita un proxy H.264/AAC generado con FFmpeg.

use super::{MediaInfo, MediaKind};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewSupport {
    /// Chromium lo reproduce en cualquier Windows 10/11.
    Native,
    /// Suele funcionar, pero depende del equipo (HEVC por hardware, MKV…).
    /// La interfaz lo intenta y, si falla, pide un proxy.
    Probable,
    /// Hay que generar un proxy para verlo.
    NeedsProxy,
}

pub fn classify(kind: MediaKind, info: &MediaInfo, path: &Path) -> PreviewSupport {
    match kind {
        MediaKind::Image => classify_image(path),
        MediaKind::Audio => classify_audio_only(info),
        MediaKind::Video => classify_video(info, path),
    }
}

fn classify_image(path: &Path) -> PreviewSupport {
    match super::scan::extension_of(path).as_deref() {
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif") => PreviewSupport::Native,
        _ => PreviewSupport::NeedsProxy,
    }
}

fn container_family(info: &MediaInfo) -> &'static str {
    let c = info.container.as_str();
    if c.contains("mp4") || c.contains("mov") {
        "mp4"
    } else if c.contains("webm") || c.contains("matroska") {
        // FFmpeg informa "matroska,webm" para ambos; el códec decide.
        "matroska"
    } else if c == "ogg" {
        "ogg"
    } else if c == "wav" {
        "wav"
    } else if c == "flac" {
        "flac"
    } else if c == "mp3" {
        "mp3"
    } else if c == "aac" {
        "aac"
    } else {
        "other"
    }
}

fn audio_codec_ok(codec: &str, family: &str) -> bool {
    match codec {
        "aac" | "mp3" | "opus" | "vorbis" | "flac" => true,
        // Chromium solo admite PCM dentro de WAV.
        c if c.starts_with("pcm_") => family == "wav",
        _ => false,
    }
}

fn classify_audio_only(info: &MediaInfo) -> PreviewSupport {
    let family = container_family(info);
    let Some(audio) = &info.audio else {
        return PreviewSupport::NeedsProxy;
    };
    let container_ok = matches!(family, "mp4" | "matroska" | "ogg" | "wav" | "flac" | "mp3" | "aac");
    if container_ok && audio_codec_ok(&audio.codec, family) {
        PreviewSupport::Native
    } else {
        PreviewSupport::NeedsProxy
    }
}

fn classify_video(info: &MediaInfo, path: &Path) -> PreviewSupport {
    let family = container_family(info);
    let is_webm_file = super::scan::extension_of(path).as_deref() == Some("webm");
    let Some(video) = &info.video else {
        return PreviewSupport::NeedsProxy;
    };
    if let Some(audio) = &info.audio {
        if !audio_codec_ok(&audio.codec, family) {
            // Sin proxy se vería pero sin sonido (AC-3, PCM en MOV, DTS…).
            return PreviewSupport::NeedsProxy;
        }
    }

    let eight_bit_420 = video
        .pixel_format
        .as_deref()
        .is_none_or(|p| matches!(p, "yuv420p" | "yuvj420p" | "nv12"));

    let video_support = match video.codec.as_str() {
        // Chromium no decodifica H.264 de 10 bits ni 4:2:2/4:4:4.
        "h264" if eight_bit_420 => PreviewSupport::Native,
        "vp8" | "vp9" | "av1" => PreviewSupport::Native,
        // HEVC depende de la GPU y de la extensión HEVC de Windows.
        "hevc" => PreviewSupport::Probable,
        _ => PreviewSupport::NeedsProxy,
    };

    match (video_support, family) {
        (PreviewSupport::NeedsProxy, _) => PreviewSupport::NeedsProxy,
        (s, "mp4") => s,
        // WebM con VP8/VP9/AV1 es nativo; MKV depende de la versión de WebView2.
        (PreviewSupport::Native, "matroska") if is_webm_file && video.codec != "h264" => PreviewSupport::Native,
        (_, "matroska") => PreviewSupport::Probable,
        _ => PreviewSupport::NeedsProxy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{AudioInfo, VideoInfo};

    fn video(container: &str, codec: &str, pix: &str, audio: Option<&str>) -> MediaInfo {
        MediaInfo {
            container: container.into(),
            video: Some(VideoInfo {
                codec: codec.into(),
                pixel_format: Some(pix.into()),
                ..Default::default()
            }),
            audio: audio.map(|a| AudioInfo {
                codec: a.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    const MP4: &str = "mov,mp4,m4a,3gp,3g2,mj2";

    #[test]
    fn classifies_common_cases() {
        let p = Path::new("x.mp4");
        assert_eq!(classify(MediaKind::Video, &video(MP4, "h264", "yuv420p", Some("aac")), p), PreviewSupport::Native);
        assert_eq!(classify(MediaKind::Video, &video(MP4, "h264", "yuv420p10le", Some("aac")), p), PreviewSupport::NeedsProxy);
        assert_eq!(classify(MediaKind::Video, &video(MP4, "hevc", "yuv420p", Some("aac")), p), PreviewSupport::Probable);
        assert_eq!(classify(MediaKind::Video, &video(MP4, "prores", "yuv422p10le", Some("pcm_s16le")), p), PreviewSupport::NeedsProxy);
        assert_eq!(classify(MediaKind::Video, &video(MP4, "h264", "yuv420p", Some("ac3")), p), PreviewSupport::NeedsProxy);
        assert_eq!(classify(MediaKind::Video, &video("avi", "mpeg4", "yuv420p", None), p), PreviewSupport::NeedsProxy);
        let mkv = video("matroska,webm", "vp9", "yuv420p", Some("opus"));
        assert_eq!(classify(MediaKind::Video, &mkv, Path::new("x.mkv")), PreviewSupport::Probable);
        assert_eq!(classify(MediaKind::Video, &mkv, Path::new("x.webm")), PreviewSupport::Native);
    }

    #[test]
    fn classifies_audio_and_images() {
        let wav = MediaInfo {
            container: "wav".into(),
            audio: Some(AudioInfo { codec: "pcm_s24le".into(), ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(classify(MediaKind::Audio, &wav, Path::new("a.wav")), PreviewSupport::Native);
        let wma = MediaInfo {
            container: "asf".into(),
            audio: Some(AudioInfo { codec: "wmav2".into(), ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(classify(MediaKind::Audio, &wma, Path::new("a.wma")), PreviewSupport::NeedsProxy);
        assert_eq!(classify(MediaKind::Image, &MediaInfo::default(), Path::new("p.PNG")), PreviewSupport::Native);
        assert_eq!(classify(MediaKind::Image, &MediaInfo::default(), Path::new("p.tiff")), PreviewSupport::NeedsProxy);
    }
}
