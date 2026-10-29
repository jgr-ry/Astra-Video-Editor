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
use crate::timeline::speed::SpeedCurve;
use crate::timeline::style::{Look, TextSpec, TransitionKind};
use crate::timeline::{Clip, Frame, TimeBase, TrackKind};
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

/// De dónde salen los píxeles de una capa.
#[derive(Debug, Clone, PartialEq)]
pub enum VisualSource {
    File { path: PathBuf, is_image: bool, display: (u32, u32) },
    Text(TextSpec),
    Fill(crate::timeline::style::Fill),
}

/// Tramo de una transición en el que participa un clip (relativo al rango).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionWindow {
    pub kind: TransitionKind,
    pub start: Frame,
    pub frames: Frame,
}

impl TransitionWindow {
    /// Avance (0–1) en el fotograma `f`, si cae dentro de la transición.
    pub fn progress(&self, f: Frame) -> Option<f64> {
        (f >= self.start && f < self.start + self.frames).then(|| (f - self.start) as f64 / self.frames as f64 + 0.5 / self.frames as f64)
    }
}

/// Tiempos de un clip con curva de velocidad: qué momento del medio toca en cada
/// fotograma (la misma fórmula que la línea de tiempo y la vista previa).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveTiming {
    pub curve: SpeedCurve,
    pub tb: TimeBase,
    pub source_in_us: i64,
    pub duration: Frame,
    pub speed: f64,
    /// Inicio del clip relativo al inicio del tramo (fotogramas; puede ser negativo).
    pub clip_offset: Frame,
}

impl CurveTiming {
    fn of(clip: &Clip, tb: TimeBase, clip_offset: Frame) -> Option<Self> {
        let curve = clip.speed_curve?;
        (!clip.freeze && clip.duration > 0).then_some(Self { curve, tb, source_in_us: clip.source_in_us, duration: clip.duration, speed: clip.speed, clip_offset })
    }

    /// Momento del medio (µs) en el fotograma `n` del tramo (con decimales).
    pub fn source_us(&self, n: f64) -> f64 {
        crate::timeline::speed::source_us(&self.curve, self.tb, self.source_in_us, self.duration, self.speed, n - self.clip_offset as f64)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoSegment {
    pub clip_id: Uuid,
    pub source: VisualSource,
    /// Orden de apilado (mayor = encima); dentro de una pista, por orden de aparición.
    pub z: usize,
    /// Primer fotograma de salida, relativo al inicio del rango.
    pub out_start: Frame,
    pub frames: Frame,
    /// Punto del medio donde empieza la decodificación.
    pub source_start_us: i64,
    /// Fotogramas iniciales que repiten el primero (transición antes del principio del medio).
    pub hold_head: Frame,
    pub speed: f64,
    pub look: Look,
    /// Inicio nominal del clip (relativo al rango, puede ser negativo) y su duración,
    /// para fundidos y animaciones.
    pub clip_start: Frame,
    pub clip_duration: Frame,
    /// Transición de entrada (el clip aparece) y de salida (el clip desaparece).
    pub tr_in: Option<TransitionWindow>,
    pub tr_out: Option<TransitionWindow>,
    /// LUT 3D del clip (archivo e intensidad).
    pub lut: Option<(PathBuf, f64)>,
    /// Curva de velocidad: los fotogramas se eligen uno a uno (sin `speed` fijo).
    pub curve: Option<CurveTiming>,
    /// Fotogramas por segundo del medio (para decodificarlo entero con curva).
    pub source_fps: Option<f64>,
    /// Fotogramas por segundo del proyecto (para los efectos, que van en segundos).
    pub fps: f64,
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
    /// Fotogramas desde el inicio del clip hasta el del tramo, duración del clip y fundidos.
    pub clip_offset: Frame,
    pub clip_duration: Frame,
    pub fade_in: Frame,
    pub fade_out: Frame,
    /// Fotogramas clave del volumen (sustituyen a `gain` si los hay).
    pub volume_keys: Vec<crate::timeline::style::Key>,
    /// Volumen de la pista (se multiplica por el del clip).
    pub track_gain: f64,
    /// Ecualización del clip.
    pub eq: crate::timeline::style::EqPreset,
    /// Curva de velocidad: el sonido se acelera y frena con ella (cambia el tono).
    pub curve: Option<CurveTiming>,
    /// Efecto de voz (eco o reverberación), tras la ecualización.
    pub voice: crate::timeline::style::VoiceFx,
    /// Fundidos cruzados con el clip anterior y el siguiente (pistas de audio):
    /// `(inicio, duración)` en fotogramas desde el inicio del clip.
    pub xfade_in: Option<(f64, f64)>,
    pub xfade_out: Option<(f64, f64)>,
}

impl AudioSegment {
    /// Ganancia de los fundidos en una posición (en fotogramas desde el inicio del clip).
    pub fn fade_gain(&self, pos: f64) -> f64 {
        let mut g = 1.0;
        // En un borde con fundido cruzado, ese manda (el fundido del clip no se suma).
        match self.xfade_in {
            Some((start, len)) => g *= xfade_in_gain((pos - start) / len),
            None if self.fade_in > 0 && pos < self.fade_in as f64 => g *= (pos / self.fade_in as f64).clamp(0.0, 1.0),
            None => {}
        }
        match self.xfade_out {
            Some((start, len)) => g *= xfade_in_gain(1.0 - (pos - start) / len),
            None if self.fade_out > 0 && pos > (self.clip_duration - self.fade_out) as f64 => {
                g *= ((self.clip_duration as f64 - pos) / self.fade_out as f64).clamp(0.0, 1.0)
            }
            None => {}
        }
        g
    }

    /// Ganancia total (volumen, fotogramas clave y fundidos) en una posición del clip.
    pub fn gain_at(&self, pos: f64) -> f64 {
        crate::timeline::style::eval_keys(&self.volume_keys, pos).unwrap_or(self.gain) * self.track_gain * self.fade_gain(pos)
    }
}

/// Fundido cruzado de potencia constante: el que entra sube con sin(p·π/2) y el
/// que sale baja con cos(p·π/2) (= el de entrada con 1 − p). Igual que en la vista previa.
pub fn xfade_in_gain(p: f64) -> f64 {
    (p.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin()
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
    // Con alguna pista en solo, solo suenan las pistas en solo.
    let any_solo = project.timeline.tracks.iter().any(|t| t.solo);
    let mut missing: Vec<String> = Vec::new();

    let mut z_track = 0usize;
    for track in &project.timeline.tracks {
        if track.kind == TrackKind::Video {
            z_track += 1;
        }
        // Extensiones por transición: (antes del inicio, después del final, entrada, salida).
        let mut ext: HashMap<Uuid, (Frame, Frame, Option<TransitionWindow>, Option<TransitionWindow>)> = HashMap::new();
        {
            for tr in &track.transitions {
                let Some(left) = track.clips.iter().find(|c| c.id == tr.left) else { continue };
                let (before, after) = tr.halves();
                let window = TransitionWindow { kind: tr.kind, start: left.end() - before - range.start, frames: tr.frames };
                ext.entry(tr.left).or_default().1 = after;
                ext.entry(tr.left).or_default().3 = Some(window);
                ext.entry(tr.right).or_default().0 = before;
                ext.entry(tr.right).or_default().2 = Some(window);
            }
        }
        for (order, clip) in track.clips.iter().enumerate() {
            if !clip.enabled {
                continue;
            }
            let media_item = clip.media_id().and_then(|id| media.get(&id)).copied();
            if clip.media_id().is_some() && media_item.is_none() {
                continue;
            }
            let (pre, post, tr_in, tr_out) = ext.get(&clip.id).copied().unwrap_or_default();
            // Audio: en las pistas de audio, las transiciones son fundidos cruzados (el
            // clip suena también en la parte de la transición fuera de él); en las de
            // vídeo, el sonido no se alarga.
            let (apre, apost, ain, aout) = if track.kind == TrackKind::Audio { (pre, post, tr_in, tr_out) } else { (0, 0, None, None) };
            if let Some(m) = media_item {
                let wants_audio = !track.muted
                    && (!any_solo || track.solo)
                    && !clip.muted
                    && !clip.freeze
                    && m.info.audio.is_some()
                    && match track.kind {
                        TrackKind::Video => !clip.audio_detached && m.kind == MediaKind::Video,
                        TrackKind::Audio => true,
                    };
                let mut from = (clip.start - apre).max(range.start);
                let to = (clip.end() + apost).min(range.end);
                let curved = clip.speed_curve.is_some() && !clip.freeze;
                let src_at = |f: Frame| {
                    if curved {
                        clip.source_at(tb, (f - clip.start) as f64).round() as i64
                    } else {
                        clip.source_in_us + tb.source_span_us(f - clip.start, clip.speed)
                    }
                };
                // Antes del principio del medio no hay sonido que leer.
                while from < clip.start && src_at(from) < 0 {
                    from += 1;
                }
                let rel = |w: Option<TransitionWindow>| w.map(|w| ((w.start + range.start - clip.start) as f64, w.frames as f64));
                if wants_audio && (clip.volume > 0.0 || clip.look.keyframes.volume.iter().any(|k| k.value > 0.0)) && to > from {
                    if !available(m) && !missing.contains(&m.name) {
                        missing.push(m.name.clone());
                    }
                    audio.push(AudioSegment {
                        clip_id: clip.id,
                        path: m.path.clone(),
                        out_start: from - range.start,
                        frames: to - from,
                        source_start_us: src_at(from),
                        speed: clip.speed,
                        gain: clip.volume,
                        source_channels: m.info.audio.as_ref().and_then(|a| a.channels),
                        clip_offset: from - clip.start,
                        clip_duration: clip.duration,
                        fade_in: clip.audio_fade_in,
                        fade_out: clip.audio_fade_out,
                        volume_keys: clip.look.keyframes.volume.clone(),
                        track_gain: track.volume,
                        eq: clip.eq,
                        curve: CurveTiming::of(clip, tb, clip.start - from),
                        voice: clip.voice,
                        xfade_in: rel(ain),
                        xfade_out: rel(aout),
                    });
                }
            }
            if track.kind != TrackKind::Video || track.hidden {
                continue;
            }
            let source = match (media_item, clip.text()) {
                (Some(m), _) if m.kind != MediaKind::Audio => {
                    let display = m.info.video.as_ref().map(|v| v.display_size()).unwrap_or((0, 0));
                    if display.0 == 0 || display.1 == 0 {
                        continue;
                    }
                    if !available(m) && !missing.contains(&m.name) {
                        missing.push(m.name.clone());
                    }
                    VisualSource::File { path: m.path.clone(), is_image: m.kind == MediaKind::Image, display }
                }
                (None, Some(text)) => VisualSource::Text(text.clone()),
                (None, None) if clip.fill().is_some() => VisualSource::Fill(clip.fill().expect("relleno").clone()),
                _ => continue,
            };
            let from = (clip.start - pre).max(range.start);
            let to = (clip.end() + post).min(range.end);
            if to <= from {
                continue;
            }
            // La LUT solo cuenta en los clips de un medio (como en la vista previa); una
            // que ya no está en el proyecto se ignora, igual que en la vista previa.
            let lut = match (&clip.look.lut, &source) {
                (Some(r), VisualSource::File { .. }) if r.intensity > 0.0 => project.luts.iter().find(|l| l.id == r.id).map(|item| {
                    if !item.path.is_file() && !missing.contains(&item.name) {
                        missing.push(item.name.clone());
                    }
                    (item.path.clone(), r.intensity)
                }),
                _ => None,
            };
            let curve = CurveTiming::of(clip, tb, clip.start - from);
            let mut source_start_us = clip.source_in_us + clip.source_advance(tb, from - clip.start);
            let mut hold_head = 0;
            if curve.is_some() {
                // Con curva se elige cada fotograma; antes del inicio del medio se repite el primero.
                source_start_us = clip.source_at(tb, (from - clip.start) as f64).floor().max(0.0) as i64;
            } else if clip.freeze {
                // Se decodifica un único fotograma y se repite.
                hold_head = (to - from - 1).max(0);
            } else if source_start_us < 0 {
                hold_head = tb.us_to_frames_round((-source_start_us as f64 / clip.speed).round() as i64);
                source_start_us = 0;
            }
            video.push(VideoSegment {
                clip_id: clip.id,
                source,
                z: z_track * 100_000 + order,
                out_start: from - range.start,
                frames: to - from,
                source_start_us,
                hold_head,
                speed: clip.speed,
                look: clip.look.clone(),
                clip_start: clip.start - range.start,
                clip_duration: clip.duration,
                tr_in,
                tr_out,
                lut,
                curve,
                fps: tb.rate.as_f64(),
                source_fps: media_item.and_then(|m| m.info.video.as_ref()).and_then(|v| v.frame_rate.or(v.nominal_frame_rate)).map(|r| r.as_f64()).filter(|r| r.is_finite() && *r > 0.0),
            });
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
        assert_eq!(first.clip_start, -60);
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
    fn volume_keys_make_a_silent_clip_audible() {
        let v = item("a.mp4", MediaKind::Video, 4.0, true);
        let mut p = project_with(vec![v.clone()]);
        add(&mut p, &[v.id]);
        let c = &mut p.timeline.tracks[0].clips[0];
        c.volume = 0.0;
        assert!(build_plan(&p, None, |_| true).unwrap().audio.is_empty(), "sin claves, en silencio no se mezcla");
        let c = &mut p.timeline.tracks[0].clips[0];
        c.look.keyframes.volume = vec![crate::timeline::style::Key { frame: 0, value: 0.0, ease: Default::default() }, crate::timeline::style::Key { frame: 30, value: 1.0, ease: Default::default() }];
        let plan = build_plan(&p, None, |_| true).unwrap();
        assert_eq!(plan.audio.len(), 1, "la subida de volumen se exporta");
        assert_eq!(plan.audio[0].gain_at(40.0), 1.0);
    }

    #[test]
    fn solo_and_track_volume() {
        let v = item("a.mp4", MediaKind::Video, 4.0, true);
        let mut p = project_with(vec![v.clone()]);
        add(&mut p, &[v.id]);
        p.timeline.tracks[0].volume = 0.5;
        let plan = build_plan(&p, None, |_| true).unwrap();
        assert_eq!(plan.audio[0].track_gain, 0.5);
        assert_eq!(plan.audio[0].gain_at(10.0), 0.5);
        // Otra pista en solo deja en silencio a las demás.
        let audio_track = p.timeline.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        p.timeline.tracks[audio_track].solo = true;
        assert!(build_plan(&p, None, |_| true).unwrap().audio.is_empty());
        p.timeline.tracks[0].solo = true;
        assert_eq!(build_plan(&p, None, |_| true).unwrap().audio.len(), 1);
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
        let is_image = |s: &&VideoSegment| matches!(s.source, VisualSource::File { is_image: true, .. });
        let image = plan.video.iter().find(is_image).unwrap();
        let clip = plan.video.iter().find(|s| !is_image(s)).unwrap();
        assert!(image.z > clip.z);
        assert_eq!(plan.range.end, 150, "la imagen dura 5 s por defecto");
    }

    #[test]
    fn transitions_extend_both_clips_and_text_is_planned() {
        use crate::timeline::style::{TextSpec, TransitionKind};
        let a = item("a.mp4", MediaKind::Video, 4.0, false);
        let b = item("b.mp4", MediaKind::Video, 4.0, false);
        let mut p = project_with(vec![a.clone(), b.clone()]);
        let lookup = media_lookup(&p.media);
        let ctx = Ctx { media: &lookup, tb: TimeBase::new(p.settings.frame_rate) };
        // b empieza 1 s dentro de su medio: hay material antes para la transición.
        let items = vec![
            NewClip { media_id: a.id, track_id: None, start: Some(0), source_in_us: None, duration: Some(60) },
            NewClip { media_id: b.id, track_id: None, start: Some(60), source_in_us: Some(100_000), duration: Some(60) },
        ];
        let r = apply(&mut p.timeline, TimelineOp::AddClips { items, mode: PlaceMode::Overwrite }, &ctx).unwrap();
        let (l, rr) = (r.selection[0], r.selection[1]);
        apply(&mut p.timeline, TimelineOp::AddTransition { left_clip_id: l, right_clip_id: rr, kind: TransitionKind::Dissolve, frames: 20 }, &ctx).unwrap();
        apply(&mut p.timeline, TimelineOp::AddText { text: TextSpec::default(), track_id: None, start: 0, duration: Some(30), look: None }, &ctx).unwrap();
        let plan = build_plan(&p, None, |_| true).unwrap();
        let sa = plan.video.iter().find(|s| s.clip_id == l).unwrap();
        let sb = plan.video.iter().find(|s| s.clip_id == rr).unwrap();
        assert_eq!((sa.out_start, sa.frames), (0, 70), "el saliente sigue 10 fotogramas tras el corte");
        assert_eq!((sb.out_start, sb.frames), (50, 70), "el entrante empieza 10 antes");
        // b solo tiene 0,1 s (3 fotogramas) antes de su entrada: los 7 restantes repiten el primero.
        assert_eq!(sb.source_start_us, 0);
        assert_eq!(sb.hold_head, 7);
        assert_eq!(sa.tr_out.unwrap().start, 50);
        assert_eq!(sb.tr_in.unwrap().progress(50).unwrap(), 0.025);
        assert!(sb.z > sa.z, "el entrante se dibuja encima");
        let text = plan.video.iter().find(|s| matches!(s.source, VisualSource::Text(_))).unwrap();
        assert!(text.z > sb.z, "el texto va en una pista superior");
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
