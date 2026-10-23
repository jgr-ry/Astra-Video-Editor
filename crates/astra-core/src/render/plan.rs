//! Plan de render: qué fragmento de qué medio aparece (o suena) en cada
//! fotograma de la exportación.
//!
//! Las reglas son las mismas que usa el monitor de programa
//! (`videoLayersAt` y `audibleClipsAt` en `src/lib/timeline.ts`):
//! - vídeo: pistas de vídeo visibles, clips activados; las pistas posteriores
//!   quedan encima;
//! - audio: pistas sin silenciar, clips activados y sin silenciar; un clip de
//!   vídeo aporta su audio salvo que se haya separado.

use crate::media::{MediaItem, MediaKind};
use crate::project::Project;
use crate::timeline::{Frame, TimeBase, TrackKind};
use crate::{AstraError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

/// Intervalo `[start, end)` de la línea de tiempo, en fotogramas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameRange {
    pub start: Frame,
    pub end: Frame,
}

impl FrameRange {
    pub fn len(&self) -> Frame {
        (self.end - self.start).max(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoSegment {
    pub clip_id: Uuid,
    pub path: PathBuf,
    pub is_image: bool,
    /// Orden de apilado (mayor = encima).
    pub z: usize,
    /// Primer fotograma de salida, relativo al inicio del rango.
    pub out_start: Frame,
    pub frames: Frame,
    /// Punto del medio donde empieza la decodificación.
    pub source_start_us: i64,
    pub speed: f64,
    /// Tamaño con el que se ve el medio (rotación aplicada).
    pub display: (u32, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioSegment {
    pub clip_id: Uuid,
    pub path: PathBuf,
    pub out_start: Frame,
    pub frames: Frame,
    pub source_start_us: i64,
    pub speed: f64,
    /// Ganancia lineal (1 = original).
    pub gain: f64,
    /// Canales del audio de origen (si se conocen).
    pub source_channels: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct RenderPlan {
    pub range: FrameRange,
    pub video: Vec<VideoSegment>,
    pub audio: Vec<AudioSegment>,
}

/// Duración total de la línea de tiempo (final del último clip).
pub fn timeline_end(project: &Project) -> Frame {
    project
        .timeline
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| c.end()))
        .max()
        .unwrap_or(0)
}

/// Construye el plan. `available` indica si el archivo de un medio existe; si
/// falta alguno que se necesita, se devuelve un error con sus nombres.
pub fn build_plan(project: &Project, range: Option<FrameRange>, available: impl Fn(&MediaItem) -> bool) -> Result<RenderPlan> {
    let end = timeline_end(project);
    let range = match range {
        Some(r) => FrameRange { start: r.start.max(0), end: r.end.min(end) },
        None => FrameRange { start: 0, end },
    };
    if range.is_empty() {
        return Err(AstraError::InvalidInput(
            "La línea de tiempo (o el tramo elegido) está vacía: añade clips para poder exportar.".into(),
        ));
    }
    let tb = TimeBase::new(project.settings.frame_rate);
    let media: HashMap<Uuid, &MediaItem> = project.media.iter().map(|m| (m.id, m)).collect();
    let mut video = Vec::new();
    let mut audio = Vec::new();
    let mut missing: Vec<String> = Vec::new();

    let mut z = 0usize;
    for track in &project.timeline.tracks {
        if track.kind == TrackKind::Video {
            z += 1;
        }
        for clip in &track.clips {
            if !clip.enabled {
                continue;
            }
            let from = clip.start.max(range.start);
            let to = clip.end().min(range.end);
            if to <= from {
                continue;
            }
            let Some(m) = media.get(&clip.media_id()).copied() else { continue };
            let source_start_us = clip.source_in_us + tb.source_span_us(from - clip.start, clip.speed);
            let wants_video = track.kind == TrackKind::Video && !track.hidden && m.kind != MediaKind::Audio;
            let has_audio = m.info.audio.is_some();
            let wants_audio = !track.muted
                && !clip.muted
                && has_audio
                && match track.kind {
                    TrackKind::Video => !clip.audio_detached && m.kind == MediaKind::Video,
                    TrackKind::Audio => true,
                };
            if (wants_video || wants_audio) && !available(m) && !missing.contains(&m.name) {
                missing.push(m.name.clone());
            }
            if wants_video {
                let display = m.info.video.as_ref().map(|v| v.display_size()).unwrap_or((0, 0));
                if display.0 > 0 && display.1 > 0 {
                    video.push(VideoSegment {
                        clip_id: clip.id,
                        path: m.path.clone(),
                        is_image: m.kind == MediaKind::Image,
                        z,
                        out_start: from - range.start,
                        frames: to - from,
                        source_start_us,
                        speed: clip.speed,
                        display,
                    });
                }
            }
            if wants_audio && clip.volume > 0.0 {
                audio.push(AudioSegment {
                    clip_id: clip.id,
                    path: m.path.clone(),
                    out_start: from - range.start,
                    frames: to - from,
                    source_start_us,
                    speed: clip.speed,
                    gain: clip.volume,
                    source_channels: m.info.audio.as_ref().and_then(|a| a.channels),
                });
            }
        }
    }
    if !missing.is_empty() {
        return Err(AstraError::InvalidInput(format!(
            "Faltan archivos de medios usados en la exportación: {}. Localízalos antes de exportar.",
            missing.join(", ")
        )));
    }
    video.sort_by_key(|s| (s.z, s.out_start));
    audio.sort_by_key(|s| s.out_start);
    Ok(RenderPlan { range, video, audio })
}

/// Rectángulo donde se dibuja un medio de `src` encajado («contain») y
/// centrado en un lienzo `dst`, igual que `object-fit: contain` en la vista previa.
/// Devuelve `(ancho, alto, x, y)`.
pub fn contain(src: (u32, u32), dst: (u32, u32)) -> (u32, u32, i32, i32) {
    let (sw, sh) = (src.0.max(1) as f64, src.1.max(1) as f64);
    let (dw, dh) = (dst.0 as f64, dst.1 as f64);
    let scale = (dw / sw).min(dh / sh);
    let w = ((sw * scale).round() as u32).clamp(1, dst.0.max(1));
    let h = ((sh * scale).round() as u32).clamp(1, dst.1.max(1));
    let x = (dst.0 as i32 - w as i32) / 2;
    let y = (dst.1 as i32 - h as i32) / 2;
    (w, h, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{AudioInfo, Fingerprint, MediaInfo, VideoInfo};
    use crate::project::ProjectSettings;
    use crate::timeline::ops::{apply, Ctx, NewClip, PlaceMode, TimelineOp};
    use crate::timeline::media_lookup;

    fn item(name: &str, kind: MediaKind, secs: f64, audio: bool) -> MediaItem {
        MediaItem {
            id: Uuid::new_v4(),
            name: name.into(),
            path: PathBuf::from(format!("/m/{name}")),
            relative_path: None,
            kind,
            fingerprint: Fingerprint { size: 1, hash: "x".into() },
            info: MediaInfo {
                duration: if kind == MediaKind::Image { None } else { Some(secs) },
                video: (kind != MediaKind::Audio).then(|| VideoInfo { width: 1280, height: 720, ..Default::default() }),
                audio: audio.then(AudioInfo::default),
                ..Default::default()
            },
            bin_id: None,
            favorite: false,
            imported_at: chrono::Utc::now(),
        }
    }

    fn project_with(items: Vec<MediaItem>) -> Project {
        let mut p = Project::new("p", ProjectSettings::default());
        p.media = items;
        p
    }

    fn add(p: &mut Project, ids: &[Uuid]) {
        let lookup = media_lookup(&p.media);
        let op = TimelineOp::AddClips {
            items: ids.iter().map(|&id| NewClip { media_id: id, track_id: None, start: None, duration: None, source_in_us: None }).collect(),
            mode: PlaceMode::Overwrite,
        };
        apply(&mut p.timeline, op, &Ctx { media: &lookup, tb: TimeBase::new(p.settings.frame_rate) }).unwrap();
    }

    #[test]
    fn video_with_audio_contributes_both_and_respects_range() {
        let v = item("a.mp4", MediaKind::Video, 4.0, true);
        let w = item("b.mp4", MediaKind::Video, 2.0, false);
        let mut p = project_with(vec![v.clone(), w.clone()]);
        add(&mut p, &[v.id, w.id]);
        let plan = build_plan(&p, Some(FrameRange { start: 60, end: 150 }), |_| true).unwrap();
        assert_eq!(plan.range, FrameRange { start: 60, end: 150 });
        assert_eq!(plan.video.len(), 2);
        let first = &plan.video[0];
        assert_eq!((first.out_start, first.frames), (0, 60));
        assert_eq!(first.source_start_us, 2_000_000);
        let second = &plan.video[1];
        assert_eq!((second.out_start, second.frames, second.source_start_us), (60, 30, 0));
        // Solo el primero tiene audio.
        assert_eq!(plan.audio.len(), 1);
        assert_eq!(plan.audio[0].frames, 60);
    }

    #[test]
    fn hidden_muted_disabled_and_detached_are_skipped() {
        let v = item("a.mp4", MediaKind::Video, 4.0, true);
        let mut p = project_with(vec![v.clone()]);
        add(&mut p, &[v.id]);
        p.timeline.tracks[0].hidden = true;
        let plan = build_plan(&p, None, |_| true).unwrap();
        assert!(plan.video.is_empty());
        // Ocultar la pista de vídeo no silencia su audio (igual que en la vista previa).
        assert_eq!(plan.audio.len(), 1);
        p.timeline.tracks[0].hidden = false;
        p.timeline.tracks[0].clips[0].audio_detached = true;
        let plan = build_plan(&p, None, |_| true).unwrap();
        assert_eq!(plan.video.len(), 1);
        assert!(plan.audio.is_empty());
        p.timeline.tracks[0].clips[0].enabled = false;
        assert!(build_plan(&p, None, |_| true).unwrap().video.is_empty());
    }

    #[test]
    fn later_video_tracks_stack_on_top() {
        let a = item("a.mp4", MediaKind::Video, 2.0, false);
        let b = item("b.png", MediaKind::Image, 0.0, false);
        let mut p = project_with(vec![a.clone(), b.clone()]);
        add(&mut p, &[a.id]);
        let lookup = media_lookup(&p.media);
        let ctx = Ctx { media: &lookup, tb: TimeBase::new(p.settings.frame_rate) };
        apply(&mut p.timeline, TimelineOp::AddTrack { kind: TrackKind::Video, index: None }, &ctx).unwrap();
        let top = p.timeline.tracks.iter().filter(|t| t.kind == TrackKind::Video).nth(1).unwrap().id;
        apply(
            &mut p.timeline,
            TimelineOp::AddClips { items: vec![NewClip { media_id: b.id, track_id: Some(top), start: Some(0), duration: None, source_in_us: None }], mode: PlaceMode::Overwrite },
            &ctx,
        )
        .unwrap();
        let plan = build_plan(&p, None, |_| true).unwrap();
        let image = plan.video.iter().find(|s| s.is_image).unwrap();
        let clip = plan.video.iter().find(|s| !s.is_image).unwrap();
        assert!(image.z > clip.z);
        assert_eq!(plan.range.end, 150, "la imagen dura 5 s por defecto");
    }

    #[test]
    fn missing_media_and_empty_timeline_are_reported() {
        let v = item("Falta.mp4", MediaKind::Video, 1.0, false);
        let mut p = project_with(vec![v.clone()]);
        let err = build_plan(&p, None, |_| true).unwrap_err().to_string();
        assert!(err.contains("vacía"), "{err}");
        add(&mut p, &[v.id]);
        let err = build_plan(&p, None, |_| false).unwrap_err().to_string();
        assert!(err.contains("Falta.mp4"), "{err}");
    }

    #[test]
    fn contain_centres_like_object_fit() {
        assert_eq!(contain((1920, 1080), (1920, 1080)), (1920, 1080, 0, 0));
        assert_eq!(contain((1080, 1920), (1920, 1080)), (608, 1080, 656, 0));
        assert_eq!(contain((640, 480), (1280, 720)), (960, 720, 160, 0));
        assert_eq!(contain((4000, 1000), (1920, 1080)), (1920, 480, 0, 300));
    }
}
