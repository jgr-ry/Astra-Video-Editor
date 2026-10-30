//! Operaciones de edición sobre la línea de tiempo.
//!
//! Cada operación es un valor serializable que envía la interfaz. Se aplica
//! dentro de `Session::mutate`, así que cada una es un paso de deshacer y, si
//! falla o deja la línea de tiempo inválida, el proyecto queda intacto.
//!
//! Las operaciones interactivas (recortar, roll, slip) se ajustan a los límites
//! (material disponible, clips vecinos) en lugar de fallar, igual que al
//! arrastrar con el ratón.

use super::style::{EqPreset, Fill, Look, TextSpec, Transition, TransitionKind};
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlaceMode {
    /// Sustituye lo que haya debajo.
    #[default]
    Overwrite,
    /// Desplaza lo que haya a partir del punto de inserción.
    Insert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Start,
    End,
}

/// Clip nuevo a partir de un medio de la biblioteca.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewClip {
    pub media_id: Uuid,
    /// Pista de destino; si falta, la primera pista libre del tipo adecuado.
    #[serde(default)]
    pub track_id: Option<Uuid>,
    /// Fotograma inicial; si falta, justo después del clip anterior de la lista
    /// (o al final de la pista si es el primero).
    #[serde(default)]
    pub start: Option<Frame>,
    #[serde(default)]
    pub source_in_us: Option<i64>,
    #[serde(default)]
    pub duration: Option<Frame>,
}

/// Texto con posición (subtítulos).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextItem {
    pub text: TextSpec,
    pub start: Frame,
    pub duration: Frame,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipVolume {
    pub clip_id: Uuid,
    pub volume: f64,
}

/// Nuevo origen de un clip (el medio procesado que sustituye al original).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSwap {
    pub clip_id: Uuid,
    pub media_id: Uuid,
    pub source_in_us: i64,
}

/// Clip copiado al portapapeles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteClip {
    pub track_id: Uuid,
    pub track_kind: TrackKind,
    /// Desplazamiento respecto al primer clip copiado.
    pub offset: Frame,
    pub clip: Clip,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)] // valores efímeros: se crean, se aplican y se descartan
pub enum TimelineOp {
    AddClips { items: Vec<NewClip>, #[serde(default)] mode: PlaceMode },
    MoveClips { clip_ids: Vec<Uuid>, delta: Frame, #[serde(default)] track_shift: i32, #[serde(default = "video_kind")] shift_kind: TrackKind },
    TrimClip { clip_id: Uuid, edge: Edge, frame: Frame, #[serde(default)] ripple: bool },
    Split { frame: Frame, #[serde(default)] clip_ids: Option<Vec<Uuid>> },
    DeleteClips { clip_ids: Vec<Uuid>, #[serde(default)] ripple: bool },
    CloseGap { track_id: Uuid, frame: Frame },
    Slip { clip_id: Uuid, delta_us: i64 },
    Roll { left_clip_id: Uuid, right_clip_id: Uuid, frame: Frame },
    DuplicateClips { clip_ids: Vec<Uuid> },
    PasteClips { clips: Vec<PasteClip>, at: Frame },
    SetClipProps {
        clip_ids: Vec<Uuid>,
        #[serde(default)] enabled: Option<bool>,
        #[serde(default)] muted: Option<bool>,
        #[serde(default)] volume: Option<f64>,
        #[serde(default)] audio_detached: Option<bool>,
        #[serde(default)] audio_fade_in: Option<Frame>,
        #[serde(default)] audio_fade_out: Option<Frame>,
        #[serde(default)] eq: Option<EqPreset>,
        #[serde(default)] voice: Option<super::style::VoiceFx>,
    },
    /// Cambia el aspecto (encuadre, transformación, color…) con un parche JSON
    /// que se fusiona con el actual (`null` restablece un valor).
    UpdateLook { clip_ids: Vec<Uuid>, patch: serde_json::Value, #[serde(default)] label: Option<String> },
    /// Cambia la velocidad; la duración se adapta y lo que va detrás se desplaza.
    SetSpeed { clip_ids: Vec<Uuid>, speed: f64 },
    /// Añade un texto (título o rótulo) en una pista de vídeo.
    AddText { text: TextSpec, #[serde(default)] track_id: Option<Uuid>, start: Frame, #[serde(default)] duration: Option<Frame>, #[serde(default)] look: Option<Look> },
    /// Cambia el contenido o el estilo de un texto con un parche JSON.
    UpdateText { clip_id: Uuid, patch: serde_json::Value },
    /// Añade (o sustituye) una transición en el corte entre dos clips seguidos.
    AddTransition { left_clip_id: Uuid, right_clip_id: Uuid, kind: TransitionKind, frames: Frame },
    UpdateTransition { transition_id: Uuid, #[serde(default)] kind: Option<TransitionKind>, #[serde(default)] frames: Option<Frame> },
    RemoveTransition { transition_id: Uuid },
    /// Congela el fotograma del cabezal: parte el clip e inserta una imagen fija
    /// de `duration` fotogramas (lo que va detrás se desplaza).
    FreezeFrame { clip_id: Uuid, frame: Frame, duration: Frame },
    /// Añade varios textos en una pista nueva (p. ej. subtítulos importados).
    AddTextTrack { name: String, items: Vec<TextItem>, #[serde(default)] look: Option<Look> },
    /// Fija el volumen de varios clips a la vez (normalización).
    SetClipVolumes { items: Vec<ClipVolume>, #[serde(default)] label: Option<String> },
    /// Quita tramos de tiempo de una pista (y sus vinculados) cerrando los huecos.
    RemoveRanges { track_id: Uuid, ranges: Vec<(Frame, Frame)>, #[serde(default)] label: Option<String> },
    /// Divide un clip en varios puntos a la vez.
    SplitAt { clip_id: Uuid, frames: Vec<Frame>, #[serde(default)] label: Option<String> },
    SeparateAudio { clip_ids: Vec<Uuid> },
    Link { clip_ids: Vec<Uuid> },
    Unlink { clip_ids: Vec<Uuid> },
    AddTrack { kind: TrackKind, #[serde(default)] index: Option<usize> },
    RemoveTrack { track_id: Uuid },
    UpdateTrack {
        track_id: Uuid,
        #[serde(default)] name: Option<String>,
        #[serde(default)] locked: Option<bool>,
        #[serde(default)] hidden: Option<bool>,
        #[serde(default)] muted: Option<bool>,
        #[serde(default)] height: Option<TrackHeight>,
        #[serde(default)] volume: Option<f64>,
        #[serde(default)] solo: Option<bool>,
    },
    MoveTrack { track_id: Uuid, index: usize },
    AddMarker { frame: Frame, #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String> },
    UpdateMarker { marker_id: Uuid, #[serde(default)] frame: Option<Frame>, #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String> },
    RemoveMarker { marker_id: Uuid },
    /// Varios marcadores de una vez (p. ej. el ritmo de una canción), en un solo paso de
    /// deshacer. Los fotogramas que ya tienen un marcador se saltan.
    AddMarkers { frames: Vec<Frame>, #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String>, #[serde(default)] label: Option<String> },
    /// Añade un fondo de color o degradado (por defecto, en la pista de vídeo de más abajo).
    AddFill { fill: Fill, #[serde(default)] track_id: Option<Uuid>, start: Frame, #[serde(default)] duration: Option<Frame> },
    /// Cambia el relleno de un fondo con un parche JSON.
    UpdateFill { clip_id: Uuid, patch: serde_json::Value },
    /// Varias operaciones como un solo paso de deshacer (todas o ninguna).
    Batch { ops: Vec<TimelineOp>, label: String },
    /// Aplica (o quita, con `None`) una curva de velocidad a unos clips y sus vinculados.
    SetSpeedCurve { clip_ids: Vec<Uuid>, preset: Option<super::speed::SpeedPreset> },
    /// Cambia el medio de unos clips (p. ej. por su versión invertida o sin ruido)
    /// sin mover nada en la línea de tiempo.
    ReplaceSource { items: Vec<SourceSwap>, #[serde(default)] label: Option<String> },
}

fn video_kind() -> TrackKind {
    TrackKind::Video
}

/// Resultado de una operación: nombre para deshacer y clips que conviene seleccionar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpOutcome {
    pub label: String,
    pub selection: Vec<Uuid>,
}

impl OpOutcome {
    fn new(label: &str, selection: Vec<Uuid>) -> Self {
        Self { label: label.to_string(), selection }
    }
}

fn err<T>(m: impl Into<String>) -> Result<T> {
    Err(AstraError::InvalidInput(m.into()))
}

/// Contexto de una operación.
pub struct Ctx<'a> {
    pub media: &'a MediaLookup,
    pub tb: TimeBase,
}

impl Ctx<'_> {
    /// Límites del medio de un clip (los clips generados no tienen límite de duración).
    fn limits(&self, id: Option<Uuid>) -> Result<MediaLimits> {
        match id {
            None => Ok(MediaLimits::GENERATED),
            Some(id) => self.media.get(&id).copied().ok_or_else(|| AstraError::UnknownId(id.to_string())),
        }
    }

    /// Límites para recortar o rodar un clip: un congelado no tiene límite de duración.
    fn clip_limits(&self, c: &Clip) -> Result<MediaLimits> {
        let mut l = self.limits(c.media_id())?;
        if c.freeze {
            l.duration_us = None;
        }
        Ok(l)
    }

    /// Fotogramas máximos que puede durar un clip con este punto de entrada.
    fn max_frames(&self, limits: &MediaLimits, source_in_us: i64, speed: f64) -> Option<Frame> {
        limits.duration_us.map(|total| {
            let remaining = ((total - source_in_us).max(0) as f64 / speed).floor() as i64;
            self.tb.us_to_frames_floor(remaining)
        })
    }
}

/// Aplica una operación. Si devuelve error, quien llama descarta los cambios.
pub fn apply(tl: &mut Timeline, op: TimelineOp, ctx: &Ctx) -> Result<OpOutcome> {
    let out = match op {
        TimelineOp::AddFill { fill, track_id, start, duration } => add_fill(tl, fill, track_id, start, duration, ctx)?,
        TimelineOp::UpdateFill { clip_id, patch } => {
            let (t, c) = tl.find_clip(clip_id).ok_or_else(|| AstraError::UnknownId(clip_id.to_string()))?;
            ensure_unlocked(t)?;
            let Some(fill) = c.fill() else { return err("Este clip no es un fondo.") };
            let next: Fill = patched(fill, &patch)?;
            next.validate().map_err(AstraError::InvalidInput)?;
            tl.find_clip_mut(clip_id).expect("existe").source = ClipSource::Fill { fill: next };
            OpOutcome::new("Cambiar fondo", vec![clip_id])
        }
        TimelineOp::Batch { ops, label } => {
            if ops.is_empty() || ops.len() > 100 || ops.iter().any(|o| matches!(o, TimelineOp::Batch { .. })) {
                return err("Grupo de operaciones no válido.");
            }
            let mut selection = Vec::new();
            for o in ops {
                selection = apply(tl, o, ctx)?.selection;
            }
            OpOutcome { label: label.chars().take(60).collect(), selection }
        }
        TimelineOp::AddClips { items, mode } => add_clips(tl, items, mode, ctx)?,
        TimelineOp::MoveClips { clip_ids, delta, track_shift, shift_kind } => move_clips(tl, &clip_ids, delta, track_shift, shift_kind, ctx.tb)?,
        TimelineOp::TrimClip { clip_id, edge, frame, ripple } => trim_clip(tl, clip_id, edge, frame, ripple, ctx)?,
        TimelineOp::Split { frame, clip_ids } => split(tl, frame, clip_ids, ctx)?,
        TimelineOp::DeleteClips { clip_ids, ripple } => delete_clips(tl, &clip_ids, ripple)?,
        TimelineOp::CloseGap { track_id, frame } => close_gap(tl, track_id, frame)?,
        TimelineOp::Slip { clip_id, delta_us } => slip(tl, clip_id, delta_us, ctx)?,
        TimelineOp::Roll { left_clip_id, right_clip_id, frame } => roll(tl, left_clip_id, right_clip_id, frame, ctx)?,
        TimelineOp::DuplicateClips { clip_ids } => duplicate(tl, &clip_ids, ctx.tb)?,
        TimelineOp::PasteClips { clips, at } => paste(tl, clips, at, ctx.tb)?,
        TimelineOp::SetClipProps { clip_ids, enabled, muted, volume, audio_detached, audio_fade_in, audio_fade_out, eq, voice } => {
            set_props(tl, &clip_ids, ClipProps { enabled, muted, volume, audio_detached, audio_fade_in, audio_fade_out, eq, voice })?
        }
        TimelineOp::UpdateLook { clip_ids, patch, label } => update_look(tl, &clip_ids, &patch, label)?,
        TimelineOp::SetSpeed { clip_ids, speed } => set_speed(tl, &clip_ids, speed, ctx)?,
        TimelineOp::AddText { text, track_id, start, duration, look } => add_text(tl, text, track_id, start, duration, look, ctx)?,
        TimelineOp::UpdateText { clip_id, patch } => update_text(tl, clip_id, &patch)?,
        TimelineOp::AddTransition { left_clip_id, right_clip_id, kind, frames } => add_transition(tl, left_clip_id, right_clip_id, kind, frames)?,
        TimelineOp::UpdateTransition { transition_id, kind, frames } => {
            let t = tl
                .tracks
                .iter_mut()
                .flat_map(|t| t.transitions.iter_mut())
                .find(|t| t.id == transition_id)
                .ok_or_else(|| AstraError::UnknownId(transition_id.to_string()))?;
            if let Some(k) = kind {
                t.kind = k;
            }
            if let Some(f) = frames {
                if f < 2 {
                    return err("Una transición dura al menos 2 fotogramas.");
                }
                t.frames = f;
            }
            OpOutcome::new("Editar transición", vec![])
        }
        TimelineOp::FreezeFrame { clip_id, frame, duration } => freeze_frame(tl, clip_id, frame, duration, ctx)?,
        TimelineOp::AddTextTrack { name, items, look } => add_text_track(tl, name, items, look)?,
        TimelineOp::SetClipVolumes { items, label } => {
            for it in &items {
                if !(0.0..=4.0).contains(&it.volume) || !it.volume.is_finite() {
                    return err("El volumen debe estar entre 0 y 4 (+12 dB).");
                }
                let (t, _) = tl.find_clip(it.clip_id).ok_or_else(|| AstraError::UnknownId(it.clip_id.to_string()))?;
                ensure_unlocked(t)?;
                tl.find_clip_mut(it.clip_id).expect("existe").volume = it.volume;
            }
            OpOutcome { label: label.unwrap_or_else(|| "Cambiar volumen".into()), selection: items.iter().map(|i| i.clip_id).collect() }
        }
        TimelineOp::RemoveRanges { track_id, ranges, label } => remove_ranges(tl, track_id, ranges, label, ctx)?,
        TimelineOp::SplitAt { clip_id, frames, label } => {
            let mut frames = frames;
            frames.sort_unstable();
            frames.dedup();
            let mut current = clip_id;
            let mut parts = vec![clip_id];
            for f in frames {
                let Some((_, c)) = tl.find_clip(current) else { break };
                if f <= c.start || f >= c.end() {
                    continue;
                }
                let out = split(tl, f, Some(vec![current]), ctx)?;
                // La parte derecha del propio clip (no la de su vinculado) sigue partiéndose.
                let track = tl.find_clip(clip_id).map(|(t, _)| t.id);
                if let Some(right) = out.selection.iter().copied().find(|id| tl.find_clip(*id).map(|(t, _)| t.id) == track) {
                    current = right;
                    parts.push(right);
                }
            }
            OpOutcome { label: label.unwrap_or_else(|| "Dividir".into()), selection: parts }
        }
        TimelineOp::RemoveTransition { transition_id } => {
            let mut found = false;
            for t in &mut tl.tracks {
                let before = t.transitions.len();
                t.transitions.retain(|x| x.id != transition_id);
                found |= t.transitions.len() != before;
            }
            if !found {
                return Err(AstraError::UnknownId(transition_id.to_string()));
            }
            OpOutcome::new("Quitar transición", vec![])
        }
        TimelineOp::SeparateAudio { clip_ids } => separate_audio(tl, &clip_ids, ctx)?,
        TimelineOp::ReplaceSource { items, label } => replace_source(tl, &items, label, ctx)?,
        TimelineOp::SetSpeedCurve { clip_ids, preset } => set_speed_curve(tl, &clip_ids, preset, ctx)?,
        TimelineOp::Link { clip_ids } => link(tl, &clip_ids)?,
        TimelineOp::Unlink { clip_ids } => unlink(tl, &clip_ids)?,
        TimelineOp::AddTrack { kind, index } => {
            let id = add_track(tl, kind, index);
            OpOutcome::new("Añadir pista", vec![id])
        }
        TimelineOp::RemoveTrack { track_id } => remove_track(tl, track_id)?,
        TimelineOp::UpdateTrack { track_id, name, locked, hidden, muted, height, volume, solo } => {
            update_track(tl, track_id, TrackPatch { name, locked, hidden, muted, height, volume, solo })?
        }
        TimelineOp::MoveTrack { track_id, index } => move_track(tl, track_id, index)?,
        TimelineOp::AddMarker { frame, name, color } => {
            let id = Uuid::new_v4();
            tl.markers.push(Marker {
                id,
                frame: frame.max(0),
                name: name.unwrap_or_default(),
                color: color.filter(|c| is_hex(c)).unwrap_or_else(default_marker_color),
            });
            OpOutcome::new("Añadir marcador", vec![])
        }
        TimelineOp::UpdateMarker { marker_id, frame, name, color } => {
            let m = tl
                .markers
                .iter_mut()
                .find(|m| m.id == marker_id)
                .ok_or_else(|| AstraError::UnknownId(marker_id.to_string()))?;
            if let Some(f) = frame {
                m.frame = f.max(0);
            }
            if let Some(n) = name {
                m.name = n.trim().chars().take(200).collect();
            }
            if let Some(c) = color.filter(|c| is_hex(c)) {
                m.color = c;
            }
            OpOutcome::new("Editar marcador", vec![])
        }
        TimelineOp::AddMarkers { frames, name, color, label } => {
            if frames.len() > 10_000 {
                return err("Demasiados marcadores de una vez.");
            }
            let taken: std::collections::HashSet<Frame> = tl.markers.iter().map(|m| m.frame).collect();
            let color = color.filter(|c| is_hex(c)).unwrap_or_else(default_marker_color);
            let name: String = name.unwrap_or_default().trim().chars().take(200).collect();
            let mut wanted: Vec<Frame> = frames.into_iter().map(|f| f.max(0)).filter(|f| !taken.contains(f)).collect();
            wanted.sort_unstable();
            wanted.dedup();
            if wanted.is_empty() {
                return err("Ya hay un marcador en cada uno de esos puntos.");
            }
            for frame in wanted {
                tl.markers.push(Marker { id: Uuid::new_v4(), frame, name: name.clone(), color: color.clone() });
            }
            OpOutcome::new(label.as_deref().unwrap_or("Añadir marcadores"), vec![])
        }
        TimelineOp::RemoveMarker { marker_id } => {
            let before = tl.markers.len();
            tl.markers.retain(|m| m.id != marker_id);
            if tl.markers.len() == before {
                return Err(AstraError::UnknownId(marker_id.to_string()));
            }
            OpOutcome::new("Eliminar marcador", vec![])
        }
    };
    tl.normalize();
    tl.validate(ctx.media, ctx.tb)?;
    Ok(out)
}

fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn track_index(tl: &Timeline, id: Uuid) -> Result<usize> {
    tl.tracks
        .iter()
        .position(|t| t.id == id)
        .ok_or_else(|| AstraError::UnknownId(id.to_string()))
}

fn ensure_unlocked(t: &Track) -> Result<()> {
    if t.locked {
        err(format!("La pista «{}» está bloqueada.", t.name))
    } else {
        Ok(())
    }
}

/// Ubicación (índice de pista, índice de clip) de cada clip.
fn locate(tl: &Timeline, ids: &[Uuid]) -> Result<Vec<(usize, Uuid)>> {
    ids.iter()
        .map(|id| {
            tl.tracks
                .iter()
                .position(|t| t.clips.iter().any(|c| c.id == *id))
                .map(|ti| (ti, *id))
                .ok_or_else(|| AstraError::UnknownId(id.to_string()))
        })
        .collect()
}

/// Saca clips de sus pistas y los devuelve junto a su pista de origen.
fn take_clips(tl: &mut Timeline, ids: &[Uuid]) -> Result<Vec<(usize, Clip)>> {
    let locs = locate(tl, ids)?;
    for (ti, _) in &locs {
        ensure_unlocked(&tl.tracks[*ti])?;
    }
    let mut out = Vec::new();
    for (ti, id) in locs {
        let t = &mut tl.tracks[ti];
        let pos = t.clips.iter().position(|c| c.id == id).expect("localizado");
        out.push((ti, t.clips.remove(pos)));
    }
    Ok(out)
}

/// Recorta `c` para que empiece en `new_start` (manteniendo su final), ajustando el origen.
fn cut_head(c: &mut Clip, new_start: Frame, tb: TimeBase) {
    let consumed = new_start - c.start;
    c.reshape(tb, consumed, c.duration);
    c.start = new_start;
    // Las animaciones siguen pegadas al contenido.
    c.look.keyframes.shift(-consumed);
}

/// Libera el tramo `[start, end)` de una pista: los clips que lo ocupan se
/// recortan, se parten o se eliminan (sobrescritura).
fn carve(track: &mut Track, start: Frame, end: Frame, tb: TimeBase) {
    if end <= start {
        return;
    }
    let mut result = Vec::with_capacity(track.clips.len() + 1);
    for mut c in std::mem::take(&mut track.clips) {
        let (cs, ce) = (c.start, c.end());
        if ce <= start || cs >= end {
            result.push(c);
        } else if cs >= start && ce <= end {
            // Cubierto por completo: desaparece.
        } else if cs < start && ce > end {
            // El tramo cae en medio: se parte en dos.
            let mut right = c.clone();
            right.id = Uuid::new_v4();
            right.link_id = None;
            cut_head(&mut right, end, tb);
            // (Con curva de velocidad, la parte que queda conserva su trozo de curva.)
            c.reshape(tb, 0, start - cs);
            c.link_id = None;
            result.push(c);
            result.push(right);
        } else if cs < start {
            c.reshape(tb, 0, start - cs);
            c.link_id = None;
            result.push(c);
        } else {
            cut_head(&mut c, end, tb);
            c.link_id = None;
            result.push(c);
        }
    }
    track.clips = result;
}

/// Inserta un hueco de `amount` fotogramas en `at` en la pista `ti`. Los clips
/// vinculados a los que se desplazan (su audio separado, p. ej.) se desplazan con
/// ellos: en sus pistas también se abre el hueco, para no perder la sincronía.
fn insert_gap(tl: &mut Timeline, ti: usize, at: Frame, amount: Frame, ctx: &Ctx) -> Result<()> {
    if amount <= 0 {
        return Ok(());
    }
    let on_target: Vec<Uuid> = tl.tracks[ti].clips.iter().filter(|c| c.end() > at).map(|c| c.id).collect();
    let mut tracks: Vec<Uuid> = vec![tl.tracks[ti].id];
    for id in tl.with_linked(&on_target) {
        if let Some((t, _)) = tl.find_clip(id) {
            if !tracks.contains(&t.id) {
                tracks.push(t.id);
            }
        }
    }
    let crossing: Vec<Uuid> = tl.tracks.iter().filter(|t| tracks.contains(&t.id)).flat_map(|t| t.clips.iter().filter(|c| c.start < at && at < c.end()).map(|c| c.id)).collect();
    if !crossing.is_empty() {
        split(tl, at, Some(crossing), ctx)?;
    }
    for t in tl.tracks.iter_mut().filter(|t| tracks.contains(&t.id)) {
        if t.clips.iter().any(|c| c.start >= at) {
            ensure_unlocked(t)?;
        }
        for c in t.clips.iter_mut().filter(|c| c.start >= at) {
            c.start += amount;
        }
    }
    Ok(())
}

/// Desplaza clips `delta` fotogramas si el destino está libre (en su misma pista).
fn shift_clips(tl: &mut Timeline, ids: &HashSet<Uuid>, delta: Frame) -> Result<()> {
    if delta == 0 || ids.is_empty() {
        return Ok(());
    }
    for t in &tl.tracks {
        let moving: Vec<&Clip> = t.clips.iter().filter(|c| ids.contains(&c.id)).collect();
        if moving.is_empty() {
            continue;
        }
        ensure_unlocked(t)?;
        for c in &moving {
            let ns = c.start + delta;
            if ns < 0 {
                return err("El desplazamiento llevaría clips antes del inicio.");
            }
            let ignore: Vec<Uuid> = ids.iter().copied().collect();
            if !t.is_free(ns, ns + c.duration, &ignore) {
                return err(format!(
                    "No hay espacio en «{}» para desplazar los clips sin solaparlos (puede que un clip vinculado lo impida).",
                    t.name
                ));
            }
        }
    }
    for c in tl.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
        if ids.contains(&c.id) {
            c.start += delta;
        }
    }
    Ok(())
}

/// Clips de las mismas pistas posteriores a `from` (para cerrar huecos),
/// más sus vinculados en otras pistas para no perder la sincronía.
fn following_with_links(tl: &Timeline, track: usize, from: Frame) -> HashSet<Uuid> {
    let direct: Vec<Uuid> = tl.tracks[track].clips.iter().filter(|c| c.start >= from).map(|c| c.id).collect();
    tl.with_linked(&direct).into_iter().collect()
}

fn next_track_name(tl: &Timeline, kind: TrackKind) -> String {
    let base = if kind == TrackKind::Video { "Vídeo" } else { "Audio" };
    let mut n = tl.tracks_of(kind).count() + 1;
    while tl.tracks.iter().any(|t| t.name == format!("{base} {n}")) {
        n += 1;
    }
    format!("{base} {n}")
}

/// Añade una pista y devuelve su id. `index` es la posición entre las de su tipo.
pub fn add_track(tl: &mut Timeline, kind: TrackKind, index: Option<usize>) -> Uuid {
    let track = Track::new(kind, next_track_name(tl, kind));
    let id = track.id;
    let same: Vec<usize> = tl.tracks.iter().enumerate().filter(|(_, t)| t.kind == kind).map(|(i, _)| i).collect();
    let pos = match (index, same.last()) {
        (Some(i), _) if i < same.len() => same[i],
        (_, Some(last)) => last + 1,
        // Primera pista de ese tipo: vídeo al principio, audio al final.
        (_, None) if kind == TrackKind::Video => 0,
        _ => tl.tracks.len(),
    };
    tl.tracks.insert(pos, track);
    id
}

/// Pista de destino para un clip de tipo `kind`, que tenga libre `[start, end)` si es posible.
fn pick_track(tl: &mut Timeline, kind: TrackKind, wanted: Option<Uuid>, start: Frame, end: Frame, need_free: bool) -> Result<usize> {
    if let Some(id) = wanted {
        let i = track_index(tl, id)?;
        let t = &tl.tracks[i];
        if t.kind != kind {
            return err(if kind == TrackKind::Audio {
                "El audio va en una pista de audio."
            } else {
                "Los vídeos y las imágenes van en una pista de vídeo."
            });
        }
        ensure_unlocked(t)?;
        return Ok(i);
    }
    let candidates: Vec<usize> = tl
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == kind && !t.locked)
        .map(|(i, _)| i)
        .collect();
    let found = if need_free {
        candidates.iter().copied().find(|i| tl.tracks[*i].is_free(start, end, &[]))
    } else {
        candidates.first().copied()
    };
    Ok(match found {
        Some(i) => i,
        None => {
            let id = add_track(tl, kind, None);
            track_index(tl, id)?
        }
    })
}

// ---------------------------------------------------------------------------
// Operaciones
// ---------------------------------------------------------------------------

fn add_clips(tl: &mut Timeline, items: Vec<NewClip>, mode: PlaceMode, ctx: &Ctx) -> Result<OpOutcome> {
    if items.is_empty() {
        return err("No hay nada que añadir.");
    }
    let mut created = Vec::new();
    let mut cursor: Option<Frame> = None;
    for item in items {
        let limits = ctx.limits(Some(item.media_id))?;
        let kind = limits.track_kind();
        let source_in = item.source_in_us.unwrap_or(0).max(0);
        let max = ctx.max_frames(&limits, source_in, 1.0);
        let natural = match limits.kind {
            MediaKind::Image => ctx.tb.seconds_to_frames(DEFAULT_IMAGE_SECONDS),
            _ => max.unwrap_or(0),
        };
        let duration = item.duration.map(|d| max.map_or(d, |m| d.min(m))).unwrap_or(natural);
        if duration <= 0 {
            return err("El medio es demasiado corto para colocarlo en la línea de tiempo.");
        }

        // Pista: la indicada o la primera del tipo adecuado.
        let ti = pick_track(tl, kind, item.track_id, 0, 0, false)?;
        let start = match item.start.or(cursor) {
            Some(s) => s.max(0),
            None => tl.tracks[ti].clips.last().map(Clip::end).unwrap_or(0),
        };
        let end = start + duration;
        match mode {
            PlaceMode::Overwrite => carve(&mut tl.tracks[ti], start, end, ctx.tb),
            PlaceMode::Insert => insert_gap(tl, ti, start, duration, ctx)?,
        }
        let clip = Clip {
            id: Uuid::new_v4(),
            source: ClipSource::Media { media_id: item.media_id },
            start,
            duration,
            source_in_us: if limits.kind == MediaKind::Image { 0 } else { source_in },
            speed: 1.0,
            link_id: None,
            enabled: true,
            muted: false,
            audio_detached: false,
            volume: 1.0,
            audio_fade_in: 0,
            audio_fade_out: 0,
            look: Look::default(),
            freeze: false,
            eq: Default::default(),
            speed_curve: None,
            voice: Default::default(),
        };
        created.push(clip.id);
        tl.tracks[ti].clips.push(clip);
        tl.tracks[ti].clips.sort_by_key(|c| c.start);
        cursor = Some(end);
    }
    let label = if created.len() == 1 { "Añadir clip" } else { "Añadir clips" };
    Ok(OpOutcome::new(label, created))
}

fn move_clips(tl: &mut Timeline, ids: &[Uuid], delta: Frame, track_shift: i32, shift_kind: TrackKind, tb: TimeBase) -> Result<OpOutcome> {
    let ids = tl.with_linked(ids);
    if ids.is_empty() {
        return err("No hay clips seleccionados.");
    }
    let taken = take_clips(tl, &ids)?;
    // Nunca antes del fotograma 0: se limita el desplazamiento.
    let min_start = taken.iter().map(|(_, c)| c.start).min().unwrap_or(0);
    let delta = delta.max(-min_start);

    // Índices de pista por tipo.
    let kind_tracks = |tl: &Timeline, kind: TrackKind| -> Vec<usize> {
        tl.tracks.iter().enumerate().filter(|(_, t)| t.kind == kind).map(|(i, _)| i).collect()
    };
    let shift = if track_shift == 0 {
        0
    } else {
        let list = kind_tracks(tl, shift_kind);
        let positions: Vec<i64> = taken
            .iter()
            .filter(|(ti, _)| tl.tracks[*ti].kind == shift_kind)
            .map(|(ti, _)| list.iter().position(|x| x == ti).unwrap() as i64)
            .collect();
        let min = positions.iter().copied().min().unwrap_or(0);
        (track_shift as i64).max(-min)
    };

    // Las transiciones entre dos clips que se mueven juntos viajan con ellos.
    let moved: HashSet<Uuid> = taken.iter().map(|(_, c)| c.id).collect();
    let mut carried = Vec::new();
    for t in &mut tl.tracks {
        t.transitions.retain(|tr| {
            let both = moved.contains(&tr.left) && moved.contains(&tr.right);
            if both {
                carried.push(tr.clone());
            }
            !both
        });
    }
    // Se identifican las pistas por id: crear pistas cambia los índices.
    let taken: Vec<(Uuid, TrackKind, Clip)> = taken.into_iter().map(|(ti, c)| (tl.tracks[ti].id, tl.tracks[ti].kind, c)).collect();

    // Destino de cada clip (se crean pistas si se arrastra más allá de la última).
    let mut placed: Vec<(Uuid, Clip)> = Vec::new();
    for (src, kind, mut c) in taken {
        let dest_id = if kind == shift_kind && shift != 0 {
            let ti = track_index(tl, src)?;
            let pos = kind_tracks(tl, kind).iter().position(|x| *x == ti).unwrap() as i64 + shift;
            while pos as usize >= kind_tracks(tl, kind).len() {
                add_track(tl, kind, None);
            }
            tl.tracks[kind_tracks(tl, kind)[pos as usize]].id
        } else {
            src
        };
        c.start += delta;
        placed.push((dest_id, c));
    }
    for (dest, c) in &placed {
        let i = track_index(tl, *dest)?;
        ensure_unlocked(&tl.tracks[i])?;
        carve(&mut tl.tracks[i], c.start, c.end(), tb);
    }
    let selection: Vec<Uuid> = placed.iter().map(|(_, c)| c.id).collect();
    let dest_of: HashMap<Uuid, Uuid> = placed.iter().map(|(d, c)| (c.id, *d)).collect();
    for (dest, c) in placed {
        let i = track_index(tl, dest)?;
        tl.tracks[i].clips.push(c);
    }
    for tr in carried {
        if let (Some(l), Some(r)) = (dest_of.get(&tr.left), dest_of.get(&tr.right)) {
            if l == r {
                let i = track_index(tl, *l)?;
                tl.tracks[i].transitions.push(tr);
            }
        }
    }
    Ok(OpOutcome::new(if selection.len() == 1 { "Mover clip" } else { "Mover clips" }, selection))
}

fn trim_clip(tl: &mut Timeline, clip_id: Uuid, edge: Edge, frame: Frame, ripple: bool, ctx: &Ctx) -> Result<OpOutcome> {
    let (track, clip) = tl.find_clip(clip_id).ok_or_else(|| AstraError::UnknownId(clip_id.to_string()))?;
    ensure_unlocked(track)?;
    let clip = clip.clone();

    // Clips vinculados con el mismo borde se recortan igual.
    let partners: Vec<Uuid> = tl
        .linked_ids(clip_id)
        .into_iter()
        .filter(|id| *id != clip_id)
        .filter(|id| {
            tl.find_clip(*id).is_some_and(|(_, c)| match edge {
                Edge::Start => c.start == clip.start,
                Edge::End => c.end() == clip.end(),
            })
        })
        .collect();
    let mut group = vec![clip_id];
    group.extend(partners);

    // Límites comunes de todo el grupo.
    let (mut lo, mut hi) = (Frame::MIN, Frame::MAX);
    for id in &group {
        let (t, c) = tl.find_clip(*id).expect("existe");
        ensure_unlocked(t)?;
        let lim = ctx.clip_limits(c)?;
        match edge {
            Edge::Start => {
                hi = hi.min(c.end() - 1);
                if lim.duration_us.is_some() {
                    // No se puede retroceder más allá del principio del material.
                    lo = lo.max(c.start - c.room_before(ctx.tb));
                }
                lo = lo.max(0);
                if !ripple {
                    let prev_end = t.clips.iter().filter(|o| o.end() <= c.start && o.id != c.id).map(Clip::end).max().unwrap_or(0);
                    lo = lo.max(prev_end);
                }
            }
            Edge::End => {
                lo = lo.max(c.start + 1);
                if let Some(total) = lim.duration_us {
                    hi = hi.min(c.end() + c.room_after(ctx.tb, total));
                }
                if !ripple {
                    let next_start = t.clips.iter().filter(|o| o.start >= c.end() && o.id != c.id).map(|o| o.start).min().unwrap_or(Frame::MAX);
                    hi = hi.min(next_start);
                }
            }
        }
    }
    if lo > hi {
        return err("No se puede recortar más este clip.");
    }
    let target = frame.clamp(lo, hi);

    let label = if ripple { "Recortar clip (ripple)" } else { "Recortar clip" };
    // En ripple, lo que va detrás del grupo (y sus vinculados) se desplaza una sola vez.
    let shift = match edge {
        Edge::Start => clip.start - target,
        Edge::End => target - clip.end(),
    };
    let mut followers: HashSet<Uuid> = HashSet::new();
    if ripple {
        for id in &group {
            let (t, c) = tl.find_clip(*id).expect("existe");
            let ti = track_index(tl, t.id)?;
            followers.extend(following_with_links(tl, ti, c.end()));
        }
        followers.retain(|x| !group.contains(x));
        if shift > 0 {
            shift_clips(tl, &followers, shift)?;
        }
    }
    for id in &group {
        let clip = tl.find_clip_mut(*id).expect("existe");
        match edge {
            Edge::Start => {
                let delta = target - clip.start; // > 0 acorta, < 0 alarga
                let d = clip.duration;
                clip.reshape(ctx.tb, delta, d);
                clip.source_in_us = clip.source_in_us.max(0);
                clip.look.keyframes.shift(-delta);
                if !ripple {
                    clip.start = target;
                }
            }
            Edge::End => {
                let b = target - clip.start;
                clip.reshape(ctx.tb, 0, b);
            }
        }
    }
    if ripple && shift < 0 {
        shift_clips(tl, &followers, shift)?;
    }
    Ok(OpOutcome::new(label, vec![clip_id]))
}

fn split(tl: &mut Timeline, frame: Frame, ids: Option<Vec<Uuid>>, ctx: &Ctx) -> Result<OpOutcome> {
    let targets: Vec<Uuid> = match ids {
        Some(ids) if !ids.is_empty() => tl.with_linked(&ids),
        _ => tl
            .tracks
            .iter()
            .filter(|t| !t.locked)
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.covers(frame))
            .map(|c| c.id)
            .collect(),
    };
    let mut new_links: HashMap<Uuid, Uuid> = HashMap::new();
    let mut right_parts = Vec::new();
    for id in targets {
        let Some((t, c)) = tl.find_clip(id) else { continue };
        if !(c.start < frame && frame < c.end()) {
            continue;
        }
        ensure_unlocked(t)?;
        let ti = track_index(tl, t.id)?;
        let mut right = c.clone();
        right.id = Uuid::new_v4();
        right.link_id = c.link_id.map(|l| *new_links.entry(l).or_insert_with(Uuid::new_v4));
        cut_head(&mut right, frame, ctx.tb);
        let left = tl.tracks[ti].clips.iter_mut().find(|x| x.id == id).expect("existe");
        let keep = frame - left.start;
        left.reshape(ctx.tb, 0, keep);
        // Los fundidos y animaciones de salida pasan a la parte derecha; los de entrada se quedan.
        left.look.fade_out = 0;
        left.look.anim_out = Default::default();
        left.audio_fade_out = 0;
        right.look.fade_in = 0;
        right.look.anim_in = Default::default();
        right.audio_fade_in = 0;
        // Un texto que aparece letra a letra solo lo hace al principio (en la parte izquierda).
        if let ClipSource::Text { text } = &mut right.source {
            text.reveal = Default::default();
        }
        // La transición del final del clip sigue en el mismo corte, ahora con la parte derecha.
        let right_id = right.id;
        for tr in tl.tracks[ti].transitions.iter_mut().filter(|tr| tr.left == id) {
            tr.left = right_id;
        }
        right_parts.push(right.id);
        tl.tracks[ti].clips.push(right);
    }
    if right_parts.is_empty() {
        return err("No hay ningún clip bajo el cabezal que se pueda dividir.");
    }
    Ok(OpOutcome::new("Dividir", right_parts))
}

fn delete_clips(tl: &mut Timeline, ids: &[Uuid], ripple: bool) -> Result<OpOutcome> {
    let ids = tl.with_linked(ids);
    if ids.is_empty() {
        return err("No hay clips seleccionados.");
    }
    let taken = take_clips(tl, &ids)?;
    if ripple {
        // Por pista, de derecha a izquierda, se cierra el hueco que deja cada clip.
        let mut by_track: HashMap<usize, Vec<(Frame, Frame)>> = HashMap::new();
        for (ti, c) in &taken {
            by_track.entry(*ti).or_default().push((c.start, c.end()));
        }
        // Los vinculados se desplazan con su pareja. Si dos pistas pierden el
        // mismo tramo (vídeo y su audio separado), cada clip se desplaza una sola vez.
        let mut track_list: Vec<_> = by_track.into_iter().collect();
        track_list.sort_by_key(|(ti, _)| *ti);
        let mut moved: HashMap<(Frame, Frame), HashSet<Uuid>> = HashMap::new();
        for (ti, mut spans) in track_list {
            spans.sort_by_key(|s| std::cmp::Reverse(s.0));
            for (s, e) in spans {
                let already = moved.entry((s, e)).or_default();
                let movers: HashSet<Uuid> = following_with_links(tl, ti, e).into_iter().filter(|id| !already.contains(id)).collect();
                already.extend(movers.iter().copied());
                shift_clips(tl, &movers, -(e - s))?;
            }
        }
    }
    let label = match (ripple, ids.len()) {
        (true, _) => "Eliminar y cerrar hueco",
        (false, 1) => "Eliminar clip",
        _ => "Eliminar clips",
    };
    Ok(OpOutcome::new(label, vec![]))
}

fn close_gap(tl: &mut Timeline, track_id: Uuid, frame: Frame) -> Result<OpOutcome> {
    let ti = track_index(tl, track_id)?;
    let t = &tl.tracks[ti];
    ensure_unlocked(t)?;
    if t.clip_at(frame).is_some() {
        return err("Ahí no hay ningún hueco.");
    }
    let prev_end = t.clips.iter().filter(|c| c.end() <= frame).map(Clip::end).max().unwrap_or(0);
    let Some(next_start) = t.clips.iter().filter(|c| c.start > frame).map(|c| c.start).min() else {
        return err("No hay clips después del hueco.");
    };
    let movers = following_with_links(tl, ti, next_start);
    shift_clips(tl, &movers, -(next_start - prev_end))?;
    Ok(OpOutcome::new("Cerrar hueco", vec![]))
}

fn slip(tl: &mut Timeline, clip_id: Uuid, delta_us: i64, ctx: &Ctx) -> Result<OpOutcome> {
    let group = tl.linked_ids(clip_id);
    // Límite común: ningún clip del grupo puede salirse de su material.
    let (mut lo, mut hi) = (i64::MIN, i64::MAX);
    for id in &group {
        let (t, c) = tl.find_clip(*id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
        ensure_unlocked(t)?;
        let lim = ctx.limits(c.media_id())?;
        let Some(total) = lim.duration_us else {
            return err("Las imágenes no tienen material que deslizar.");
        };
        lo = lo.max(-c.source_in_us);
        hi = hi.min(total - c.source_in_us - c.source_advance(ctx.tb, c.duration));
    }
    let d = delta_us.clamp(lo.min(0), hi.max(0));
    for id in &group {
        let c = tl.find_clip_mut(*id).expect("existe");
        c.source_in_us += d;
    }
    Ok(OpOutcome::new("Deslizar contenido", vec![clip_id]))
}

fn roll(tl: &mut Timeline, left: Uuid, right: Uuid, frame: Frame, ctx: &Ctx) -> Result<OpOutcome> {
    let (lt, lc) = tl.find_clip(left).ok_or_else(|| AstraError::UnknownId(left.to_string()))?;
    let (rt, rc) = tl.find_clip(right).ok_or_else(|| AstraError::UnknownId(right.to_string()))?;
    if lt.id != rt.id || lc.end() != rc.start {
        return err("Los clips deben estar juntos en la misma pista.");
    }
    ensure_unlocked(lt)?;
    let (lc, rc) = (lc.clone(), rc.clone());
    let point = lc.end();
    let ll = ctx.clip_limits(&lc)?;
    let rl = ctx.clip_limits(&rc)?;
    let mut lo = lc.start + 1;
    let mut hi = rc.end() - 1;
    if let Some(total) = ll.duration_us {
        hi = hi.min(lc.end() + lc.room_after(ctx.tb, total));
    }
    if rl.duration_us.is_some() {
        lo = lo.max(point - rc.room_before(ctx.tb));
    }
    if lo > hi {
        return err("No se puede mover este punto de edición.");
    }
    let f = frame.clamp(lo, hi);
    let delta = f - point;
    let l = tl.find_clip_mut(left).expect("existe");
    let ld = l.duration;
    l.reshape(ctx.tb, 0, ld + delta);
    let r = tl.find_clip_mut(right).expect("existe");
    r.start += delta;
    let rd = r.duration;
    r.reshape(ctx.tb, delta, rd);
    r.source_in_us = r.source_in_us.max(0);
    r.look.keyframes.shift(-delta);
    Ok(OpOutcome::new("Mover punto de edición", vec![left, right]))
}

fn duplicate(tl: &mut Timeline, ids: &[Uuid], tb: TimeBase) -> Result<OpOutcome> {
    let ids = tl.with_linked(ids);
    let locs = locate(tl, &ids)?;
    let first = locs.iter().map(|(ti, id)| tl.tracks[*ti].clips.iter().find(|c| c.id == *id).unwrap().start).min().unwrap_or(0);
    let last = locs.iter().map(|(ti, id)| tl.tracks[*ti].clips.iter().find(|c| c.id == *id).unwrap().end()).max().unwrap_or(0);
    let clips: Vec<PasteClip> = locs
        .iter()
        .map(|(ti, id)| {
            let t = &tl.tracks[*ti];
            let c = t.clips.iter().find(|c| c.id == *id).unwrap().clone();
            PasteClip { track_id: t.id, track_kind: t.kind, offset: c.start - first, clip: c }
        })
        .collect();
    let mut out = paste(tl, clips, last, tb)?;
    out.label = "Duplicar".into();
    Ok(out)
}

fn paste(tl: &mut Timeline, clips: Vec<PasteClip>, at: Frame, tb: TimeBase) -> Result<OpOutcome> {
    if clips.is_empty() {
        return err("El portapapeles está vacío.");
    }
    let at = at.max(0);
    let mut links: HashMap<Uuid, Uuid> = HashMap::new();
    let mut created = Vec::new();
    for p in clips {
        let start = at + p.offset.max(0);
        let end = start + p.clip.duration.max(1);
        let wanted = tl
            .track(p.track_id)
            .filter(|t| t.kind == p.track_kind && !t.locked)
            .map(|t| t.id);
        let ti = pick_track(tl, p.track_kind, wanted, start, end, false)?;
        carve(&mut tl.tracks[ti], start, end, tb);
        let mut c = p.clip;
        c.id = Uuid::new_v4();
        c.start = start;
        c.link_id = c.link_id.map(|l| *links.entry(l).or_insert_with(Uuid::new_v4));
        created.push(c.id);
        tl.tracks[ti].clips.push(c);
    }
    Ok(OpOutcome::new("Pegar", created))
}

struct ClipProps {
    enabled: Option<bool>,
    muted: Option<bool>,
    volume: Option<f64>,
    audio_detached: Option<bool>,
    audio_fade_in: Option<Frame>,
    audio_fade_out: Option<Frame>,
    eq: Option<EqPreset>,
    voice: Option<super::style::VoiceFx>,
}

fn set_props(tl: &mut Timeline, ids: &[Uuid], p: ClipProps) -> Result<OpOutcome> {
    let ClipProps { enabled, muted, volume, audio_detached, audio_fade_in, audio_fade_out, eq, voice } = p;
    if audio_fade_in.is_some_and(|f| f < 0) || audio_fade_out.is_some_and(|f| f < 0) {
        return err("Los fundidos no pueden ser negativos.");
    }
    if let Some(v) = volume {
        if !(0.0..=4.0).contains(&v) || !v.is_finite() {
            return err("El volumen debe estar entre 0 y 4 (+12 dB).");
        }
    }
    // Activar/desactivar afecta también a los vinculados.
    let enable_ids = if enabled.is_some() { tl.with_linked(ids) } else { ids.to_vec() };
    for (ti, id) in locate(tl, &enable_ids)? {
        ensure_unlocked(&tl.tracks[ti])?;
        let c = tl.find_clip_mut(id).expect("existe");
        if let Some(e) = enabled {
            c.enabled = e;
        }
        if ids.contains(&id) {
            if let Some(m) = muted {
                c.muted = m;
            }
            if let Some(v) = volume {
                c.volume = v;
            }
            if let Some(d) = audio_detached {
                c.audio_detached = d;
            }
            if let Some(f) = audio_fade_in {
                c.audio_fade_in = f.min(c.duration);
            }
            if let Some(f) = audio_fade_out {
                c.audio_fade_out = f.min(c.duration);
            }
            if let Some(e) = eq {
                c.eq = e;
            }
            if let Some(v) = voice {
                c.voice = v;
            }
        }
    }
    let label = match (enabled, muted, volume) {
        (Some(true), _, _) => "Activar clip",
        (Some(false), _, _) => "Desactivar clip",
        (_, Some(true), _) => "Silenciar clip",
        (_, Some(false), _) => "Activar sonido del clip",
        (_, _, Some(_)) => "Cambiar volumen",
        _ if audio_fade_in.is_some() || audio_fade_out.is_some() => "Fundido de audio",
        _ if eq.is_some() => "Ecualización",
        _ if voice.is_some() => "Efecto de voz",
        _ => "Restaurar audio del vídeo",
    };
    Ok(OpOutcome::new(label, ids.to_vec()))
}

fn separate_audio(tl: &mut Timeline, ids: &[Uuid], ctx: &Ctx) -> Result<OpOutcome> {
    let mut created = Vec::new();
    for id in ids {
        let (t, c) = tl.find_clip(*id).ok_or_else(|| AstraError::UnknownId(id.to_string()))?;
        if t.kind != TrackKind::Video || c.audio_detached {
            continue;
        }
        let lim = ctx.limits(c.media_id())?;
        if !lim.has_audio || lim.kind != MediaKind::Video {
            continue;
        }
        ensure_unlocked(t)?;
        let c = c.clone();
        let link = c.link_id.unwrap_or_else(Uuid::new_v4);
        let ti = pick_track(tl, TrackKind::Audio, None, c.start, c.end(), true)?;
        let audio = Clip {
            id: Uuid::new_v4(),
            link_id: Some(link),
            audio_detached: false,
            ..c.clone()
        };
        created.push(audio.id);
        tl.tracks[ti].clips.push(audio);
        let v = tl.find_clip_mut(*id).expect("existe");
        v.audio_detached = true;
        v.link_id = Some(link);
    }
    if created.is_empty() {
        return err("Los clips seleccionados no tienen audio que separar.");
    }
    Ok(OpOutcome::new("Separar audio", created))
}

fn link(tl: &mut Timeline, ids: &[Uuid]) -> Result<OpOutcome> {
    if ids.len() < 2 {
        return err("Selecciona al menos dos clips para vincularlos.");
    }
    locate(tl, ids)?;
    let l = Uuid::new_v4();
    for id in ids {
        tl.find_clip_mut(*id).expect("existe").link_id = Some(l);
    }
    Ok(OpOutcome::new("Vincular clips", ids.to_vec()))
}

fn unlink(tl: &mut Timeline, ids: &[Uuid]) -> Result<OpOutcome> {
    let all = tl.with_linked(ids);
    locate(tl, &all)?;
    for id in &all {
        tl.find_clip_mut(*id).expect("existe").link_id = None;
    }
    Ok(OpOutcome::new("Desvincular clips", ids.to_vec()))
}

fn remove_track(tl: &mut Timeline, track_id: Uuid) -> Result<OpOutcome> {
    let i = track_index(tl, track_id)?;
    let kind = tl.tracks[i].kind;
    if kind == TrackKind::Video && tl.tracks_of(TrackKind::Video).count() == 1 {
        return err("Debe quedar al menos una pista de vídeo.");
    }
    ensure_unlocked(&tl.tracks[i])?;
    tl.tracks.remove(i);
    Ok(OpOutcome::new("Eliminar pista", vec![]))
}

/// Cambios de una pista (lo que viene en `UpdateTrack`).
struct TrackPatch {
    name: Option<String>,
    locked: Option<bool>,
    hidden: Option<bool>,
    muted: Option<bool>,
    height: Option<TrackHeight>,
    volume: Option<f64>,
    solo: Option<bool>,
}

fn update_track(tl: &mut Timeline, track_id: Uuid, patch: TrackPatch) -> Result<OpOutcome> {
    let TrackPatch { name, locked, hidden, muted, height, volume, solo } = patch;
    let t = tl.track_mut(track_id).ok_or_else(|| AstraError::UnknownId(track_id.to_string()))?;
    let mut label = "Cambiar pista";
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() {
            return err("El nombre de la pista no puede estar vacío.");
        }
        t.name = n.chars().take(80).collect();
        label = "Renombrar pista";
    }
    if let Some(l) = locked {
        t.locked = l;
        label = if l { "Bloquear pista" } else { "Desbloquear pista" };
    }
    if let Some(h) = hidden {
        t.hidden = h;
        label = if h { "Ocultar pista" } else { "Mostrar pista" };
    }
    if let Some(v) = volume {
        if !v.is_finite() || !(0.0..=4.0).contains(&v) {
            return err("El volumen de la pista debe estar entre −∞ y +12 dB.");
        }
        t.volume = v;
        label = "Volumen de la pista";
    }
    if let Some(sv) = solo {
        t.solo = sv;
        label = if sv { "Solo de la pista" } else { "Quitar el solo" };
    }
    if let Some(m) = muted {
        t.muted = m;
        label = if m { "Silenciar pista" } else { "Activar sonido de la pista" };
    }
    if let Some(h) = height {
        t.height = h;
        label = "Altura de pista";
    }
    Ok(OpOutcome::new(label, vec![]))
}

fn move_track(tl: &mut Timeline, track_id: Uuid, index: usize) -> Result<OpOutcome> {
    let i = track_index(tl, track_id)?;
    let kind = tl.tracks[i].kind;
    let track = tl.tracks.remove(i);
    let same: Vec<usize> = tl.tracks.iter().enumerate().filter(|(_, t)| t.kind == kind).map(|(i, _)| i).collect();
    let pos = if index < same.len() {
        same[index]
    } else {
        same.last().map(|l| l + 1).unwrap_or(if kind == TrackKind::Video { 0 } else { tl.tracks.len() })
    };
    tl.tracks.insert(pos, track);
    Ok(OpOutcome::new("Reordenar pistas", vec![]))
}

// ---------------------------------------------------------------------------
// Aspecto, velocidad, textos y transiciones
// ---------------------------------------------------------------------------

/// Fusión JSON (RFC 7386): los objetos se combinan y `null` borra el campo.
pub fn merge_patch(target: &mut serde_json::Value, patch: &serde_json::Value) {
    use serde_json::Value;
    if let Value::Object(p) = patch {
        if !target.is_object() {
            *target = Value::Object(Default::default());
        }
        let t = target.as_object_mut().expect("objeto");
        for (k, v) in p {
            if v.is_null() {
                t.remove(k);
            } else {
                merge_patch(t.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
    } else {
        *target = patch.clone();
    }
}

fn patched<T: Serialize + serde::de::DeserializeOwned>(value: &T, patch: &serde_json::Value) -> Result<T> {
    let mut v = serde_json::to_value(value).map_err(|e| AstraError::InvalidInput(e.to_string()))?;
    merge_patch(&mut v, patch);
    serde_json::from_value(v).map_err(|e| AstraError::InvalidInput(format!("Ajuste no válido: {e}")))
}

fn update_look(tl: &mut Timeline, ids: &[Uuid], patch: &serde_json::Value, label: Option<String>) -> Result<OpOutcome> {
    if ids.is_empty() {
        return err("No hay clips seleccionados.");
    }
    // En las pistas de audio solo tiene sentido animar el volumen.
    let audio_ok = patch.as_object().is_some_and(|o| o.keys().all(|k| k == "keyframes")) && patch["keyframes"].as_object().is_some_and(|o| o.keys().all(|k| k == "volume"));
    for (ti, id) in locate(tl, ids)? {
        ensure_unlocked(&tl.tracks[ti])?;
        if tl.tracks[ti].kind != TrackKind::Video && !audio_ok {
            continue;
        }
        let c = tl.find_clip_mut(id).expect("existe");
        let mut look = patched(&c.look, patch)?;
        look.keyframes.normalize();
        look.validate().map_err(AstraError::InvalidInput)?;
        c.look = look;
    }
    let label = label.map(|l| l.chars().take(60).collect::<String>()).unwrap_or_else(|| "Cambiar aspecto".into());
    Ok(OpOutcome { label, selection: ids.to_vec() })
}

pub const MIN_SPEED: f64 = 0.1;
pub const MAX_SPEED: f64 = 16.0;

fn set_speed(tl: &mut Timeline, ids: &[Uuid], speed: f64, ctx: &Ctx) -> Result<OpOutcome> {
    if !(MIN_SPEED..=MAX_SPEED).contains(&speed) || !speed.is_finite() {
        return err(format!("La velocidad debe estar entre {MIN_SPEED}× y {MAX_SPEED}×."));
    }
    let ids = tl.with_linked(ids);
    // Se procesan de derecha a izquierda para que los desplazamientos no se pisen.
    let mut items: Vec<(usize, Clip)> = locate(tl, &ids)?
        .into_iter()
        .map(|(ti, id)| (ti, tl.tracks[ti].clips.iter().find(|c| c.id == id).expect("existe").clone()))
        .collect();
    items.sort_by_key(|(_, c)| std::cmp::Reverse(c.start));
    let mut changed = Vec::new();
    let mut done: HashSet<Uuid> = HashSet::new();
    for (_, c) in &items {
        if done.contains(&c.id) {
            continue;
        }
        // Un clip y sus vinculados (vídeo y su audio) cambian juntos y desplazan
        // lo que va detrás una sola vez.
        let linked: HashSet<Uuid> = tl.linked_ids(c.id).into_iter().collect();
        let group: Vec<(usize, Clip)> = items.iter().filter(|(_, x)| linked.contains(&x.id) && !done.contains(&x.id)).cloned().collect();
        done.extend(group.iter().map(|(_, x)| x.id));
        let mut updates: Vec<(Uuid, Frame, f64)> = Vec::new();
        for (ti, x) in &group {
            ensure_unlocked(&tl.tracks[*ti])?;
            let lim = ctx.limits(x.media_id())?;
            if lim.duration_us.is_none() || x.freeze {
                continue; // imágenes, textos y congelados: la velocidad no tiene sentido
            }
            let source = ctx.tb.source_span_us(x.duration, x.speed);
            let mut duration = ctx.tb.us_to_frames_round((source as f64 / speed).round() as i64).max(1);
            if let Some(max) = ctx.max_frames(&lim, x.source_in_us, speed) {
                duration = duration.min(max.max(1));
            }
            updates.push((x.id, duration, x.speed / speed));
        }
        let Some(&(first, first_duration, _)) = updates.first() else { continue };
        let delta = first_duration - group.iter().find(|(_, x)| x.id == first).expect("en el grupo").1.duration;
        // Lo que va detrás (en las pistas del grupo, con sus vinculados) se desplaza,
        // también los clips seleccionados que ya se cambiaron (se procesan de derecha a izquierda).
        let mut after: HashSet<Uuid> = HashSet::new();
        for (ti, x) in &group {
            after.extend(following_with_links(tl, *ti, x.end()));
        }
        after.retain(|id| !linked.contains(id));
        let apply = |tl: &mut Timeline| {
            for (id, duration, factor) in &updates {
                let clip = tl.find_clip_mut(*id).expect("existe");
                clip.duration = *duration;
                clip.speed = speed;
                // Los fotogramas clave se estiran o encogen con el clip.
                clip.look.keyframes.rescale(*factor);
            }
        };
        if delta < 0 {
            apply(tl);
            shift_clips(tl, &after, delta)?;
        } else {
            shift_clips(tl, &after, delta)?;
            apply(tl);
        }
        changed.extend(updates.iter().map(|u| u.0));
    }
    if changed.is_empty() {
        return err("La velocidad solo se puede cambiar en clips de vídeo o audio.");
    }
    Ok(OpOutcome::new("Cambiar velocidad", changed))
}

fn add_text(tl: &mut Timeline, text: TextSpec, track_id: Option<Uuid>, start: Frame, duration: Option<Frame>, look: Option<Look>, ctx: &Ctx) -> Result<OpOutcome> {
    let duration = duration.unwrap_or_else(|| ctx.tb.seconds_to_frames(DEFAULT_IMAGE_SECONDS)).max(1);
    let start = start.max(0);
    let end = start + duration;
    // Por defecto, la pista de vídeo más alta que esté libre; si no hay, una nueva encima.
    let ti = match track_id {
        Some(id) => pick_track(tl, TrackKind::Video, Some(id), start, end, false)?,
        None => {
            let free = tl
                .tracks
                .iter()
                .enumerate()
                .rev()
                .find(|(_, t)| t.kind == TrackKind::Video && !t.locked && t.is_free(start, end, &[]))
                .map(|(i, _)| i);
            match free {
                Some(i) if tl.tracks_of(TrackKind::Video).count() > 1 && tl.tracks[i].id != tl.tracks_of(TrackKind::Video).next().expect("vídeo").id => i,
                _ => {
                    let id = add_track(tl, TrackKind::Video, None);
                    track_index(tl, id)?
                }
            }
        }
    };
    carve(&mut tl.tracks[ti], start, end, ctx.tb);
    let look = look.unwrap_or_default();
    look.validate().map_err(AstraError::InvalidInput)?;
    let clip = Clip {
        id: Uuid::new_v4(),
        source: ClipSource::Text { text: sanitize_text(text) },
        start,
        duration,
        source_in_us: 0,
        speed: 1.0,
        link_id: None,
        enabled: true,
        muted: false,
        audio_detached: false,
        volume: 1.0,
        audio_fade_in: 0,
        audio_fade_out: 0,
        look,
        freeze: false,
        eq: Default::default(),
        speed_curve: None,
        voice: Default::default(),
    };
    let id = clip.id;
    tl.tracks[ti].clips.push(clip);
    Ok(OpOutcome::new("Añadir texto", vec![id]))
}

fn sanitize_text(mut t: TextSpec) -> TextSpec {
    t.content = t.content.chars().take(2000).collect();
    t.size = t.size.clamp(0.01, 1.0);
    t.line_height = t.line_height.clamp(0.5, 3.0);
    t.letter_spacing = t.letter_spacing.clamp(-0.2, 1.0);
    t.outline = t.outline.clamp(0.0, 0.3);
    t.background_opacity = t.background_opacity.clamp(0.0, 1.0);
    for c in [&mut t.color, &mut t.outline_color, &mut t.shadow_color, &mut t.background_color] {
        if !is_hex(c) {
            *c = "#ffffff".into();
        }
    }
    t
}

fn update_text(tl: &mut Timeline, clip_id: Uuid, patch: &serde_json::Value) -> Result<OpOutcome> {
    let (t, _) = tl.find_clip(clip_id).ok_or_else(|| AstraError::UnknownId(clip_id.to_string()))?;
    ensure_unlocked(t)?;
    let c = tl.find_clip_mut(clip_id).expect("existe");
    let ClipSource::Text { text } = &c.source else {
        return err("Este clip no es un texto.");
    };
    let next = sanitize_text(patched(text, patch)?);
    c.source = ClipSource::Text { text: next };
    Ok(OpOutcome::new("Editar texto", vec![clip_id]))
}

fn add_transition(tl: &mut Timeline, left: Uuid, right: Uuid, kind: TransitionKind, frames: Frame) -> Result<OpOutcome> {
    let (lt, lc) = tl.find_clip(left).ok_or_else(|| AstraError::UnknownId(left.to_string()))?;
    let (rt, rc) = tl.find_clip(right).ok_or_else(|| AstraError::UnknownId(right.to_string()))?;
    if lt.id != rt.id || lc.end() != rc.start {
        return err("Las transiciones van entre dos clips seguidos de la misma pista.");
    }
    // En las pistas de audio, la única transición es el fundido cruzado.
    let kind = if lt.kind == TrackKind::Audio { TransitionKind::Dissolve } else { kind };
    ensure_unlocked(lt)?;
    let max = 2 * lc.duration.min(rc.duration);
    let frames = frames.clamp(2, max.max(2));
    if max < 2 {
        return err("Los clips son demasiado cortos para una transición.");
    }
    let ti = track_index(tl, lt.id)?;
    let t = &mut tl.tracks[ti];
    t.transitions.retain(|x| !(x.left == left && x.right == right));
    let id = Uuid::new_v4();
    t.transitions.push(Transition { id, left, right, kind, frames });
    Ok(OpOutcome::new("Añadir transición", vec![]))
}

fn freeze_frame(tl: &mut Timeline, clip_id: Uuid, frame: Frame, duration: Frame, ctx: &Ctx) -> Result<OpOutcome> {
    let (t, c) = tl.find_clip(clip_id).ok_or_else(|| AstraError::UnknownId(clip_id.to_string()))?;
    if t.kind != TrackKind::Video || ctx.limits(c.media_id())?.kind != MediaKind::Video || c.freeze {
        return err("Solo se puede congelar un fotograma de un clip de vídeo.");
    }
    if !(c.start <= frame && frame < c.end()) {
        return err("Coloca el cabezal sobre el clip que quieres congelar.");
    }
    if duration <= 0 {
        return err("La imagen congelada necesita una duración.");
    }
    ensure_unlocked(t)?;
    let ti = track_index(tl, t.id)?;
    let mut still = c.clone();
    still.id = Uuid::new_v4();
    still.source_in_us = c.source_at(ctx.tb, (frame - c.start) as f64).round() as i64;
    still.speed_curve = None;
    still.look.keyframes.shift(c.start - frame);
    still.start = frame;
    still.duration = duration;
    still.freeze = true;
    still.muted = true;
    still.link_id = None;
    still.audio_fade_in = 0;
    still.audio_fade_out = 0;
    still.look.fade_in = 0;
    still.look.fade_out = 0;
    still.look.anim_in = Default::default();
    still.look.anim_out = Default::default();
    // Parte el clip (y su audio vinculado) en el cabezal y desplaza lo que viene detrás.
    if frame > c.start {
        split(tl, frame, Some(vec![clip_id]), ctx)?;
    }
    let movers = following_with_links(tl, ti, frame);
    shift_clips(tl, &movers, duration)?;
    let id = still.id;
    tl.tracks[ti].clips.push(still);
    Ok(OpOutcome::new("Congelar fotograma", vec![id]))
}

fn add_fill(tl: &mut Timeline, fill: Fill, track_id: Option<Uuid>, start: Frame, duration: Option<Frame>, ctx: &Ctx) -> Result<OpOutcome> {
    fill.validate().map_err(AstraError::InvalidInput)?;
    let duration = duration.unwrap_or_else(|| ctx.tb.seconds_to_frames(DEFAULT_IMAGE_SECONDS)).max(1);
    let start = start.max(0);
    let end = start + duration;
    // Un fondo va detrás: la pista de vídeo de abajo si está libre; si no, una nueva debajo de todas.
    let ti = match track_id {
        Some(id) => pick_track(tl, TrackKind::Video, Some(id), start, end, false)?,
        None => match tl.tracks.iter().position(|t| t.kind == TrackKind::Video) {
            Some(i) if !tl.tracks[i].locked && tl.tracks[i].is_free(start, end, &[]) => i,
            _ => {
                let id = add_track(tl, TrackKind::Video, Some(0));
                track_index(tl, id)?
            }
        },
    };
    carve(&mut tl.tracks[ti], start, end, ctx.tb);
    let clip = Clip {
        id: Uuid::new_v4(),
        source: ClipSource::Fill { fill },
        start,
        duration,
        source_in_us: 0,
        speed: 1.0,
        link_id: None,
        enabled: true,
        muted: false,
        audio_detached: false,
        volume: 1.0,
        audio_fade_in: 0,
        audio_fade_out: 0,
        look: Look::default(),
        freeze: false,
        eq: Default::default(),
        speed_curve: None,
        voice: Default::default(),
    };
    let id = clip.id;
    tl.tracks[ti].clips.push(clip);
    Ok(OpOutcome::new("Añadir fondo", vec![id]))
}

fn set_speed_curve(tl: &mut Timeline, ids: &[Uuid], preset: Option<super::speed::SpeedPreset>, ctx: &Ctx) -> Result<OpOutcome> {
    let ids = tl.with_linked(ids);
    let mut changed = Vec::new();
    for (ti, id) in locate(tl, &ids)? {
        ensure_unlocked(&tl.tracks[ti])?;
        let c = tl.tracks[ti].clips.iter().find(|c| c.id == id).expect("existe");
        let lim = ctx.limits(c.media_id())?;
        if lim.duration_us.is_none() || c.freeze {
            continue; // imágenes, textos y congelados no tienen velocidad
        }
        let c = tl.find_clip_mut(id).expect("existe");
        // Un trozo de un clip con curva puede tener una media fuera de lo que admite la
        // velocidad constante: sin curva, se quedaría a una velocidad imposible de elegir.
        if preset.is_none() && c.speed_curve.is_some() && !(MIN_SPEED..=MAX_SPEED).contains(&c.speed) {
            let v = format!("{:.2}", c.speed).replace('.', ",");
            return err(format!("Sin la curva, este clip iría a {v}×; sin curva la velocidad debe estar entre {MIN_SPEED}× y {MAX_SPEED}×. Cambia antes su velocidad."));
        }
        c.speed_curve = preset.map(super::speed::SpeedCurve::new);
        changed.push(id);
    }
    if changed.is_empty() {
        return err("La curva de velocidad solo se puede aplicar a clips de vídeo o audio.");
    }
    Ok(OpOutcome::new(if preset.is_some() { "Curva de velocidad" } else { "Quitar curva de velocidad" }, changed))
}

fn replace_source(tl: &mut Timeline, items: &[SourceSwap], label: Option<String>, ctx: &Ctx) -> Result<OpOutcome> {
    if items.is_empty() {
        return err("No hay clips que cambiar.");
    }
    for it in items {
        let lim = ctx.limits(Some(it.media_id))?;
        let (track, c) = tl.find_clip(it.clip_id).ok_or_else(|| AstraError::UnknownId(it.clip_id.to_string()))?;
        ensure_unlocked(track)?;
        if c.media_id().is_none() || c.freeze {
            return err("Solo se puede cambiar el medio de un clip de vídeo o de sonido.");
        }
        // Un vídeo que suena por sí mismo no puede quedarse mudo sin avisar.
        let keeps_sound = c.audio_detached || !ctx.limits(c.media_id())?.has_audio || lim.has_audio;
        let fits = match track.kind {
            TrackKind::Audio => lim.has_audio,
            TrackKind::Video => lim.kind == MediaKind::Video && keeps_sound,
        };
        if !fits {
            return err("El medio nuevo no sirve para esta pista.");
        }
        let c = tl.find_clip_mut(it.clip_id).expect("comprobado arriba");
        c.source = ClipSource::Media { media_id: it.media_id };
        c.source_in_us = it.source_in_us.max(0);
    }
    Ok(OpOutcome::new(label.as_deref().unwrap_or("Cambiar el medio"), items.iter().map(|i| i.clip_id).collect()))
}

fn add_text_track(tl: &mut Timeline, name: String, items: Vec<TextItem>, look: Option<Look>) -> Result<OpOutcome> {
    if items.is_empty() {
        return err("No hay textos que añadir.");
    }
    let look = look.unwrap_or_default();
    look.validate().map_err(AstraError::InvalidInput)?;
    let id = add_track(tl, TrackKind::Video, None);
    let ti = track_index(tl, id)?;
    let n = name.trim();
    if !n.is_empty() {
        tl.tracks[ti].name = n.chars().take(80).collect();
    }
    let mut last_end = 0;
    let mut items = items;
    items.sort_by_key(|i| i.start);
    let mut created = Vec::new();
    for it in items {
        // Se recortan los solapes (algunos archivos SRT los tienen).
        let start = it.start.max(last_end).max(0);
        let end = (it.start + it.duration).max(start + 1);
        if end <= start {
            continue;
        }
        let clip = Clip {
            id: Uuid::new_v4(),
            source: ClipSource::Text { text: sanitize_text(it.text) },
            start,
            duration: end - start,
            source_in_us: 0,
            speed: 1.0,
            link_id: None,
            enabled: true,
            muted: false,
            audio_detached: false,
            volume: 1.0,
            audio_fade_in: 0,
            audio_fade_out: 0,
            look: look.clone(),
            freeze: false,
            eq: Default::default(),
            speed_curve: None,
            voice: Default::default(),
        };
        last_end = end;
        created.push(clip.id);
        tl.tracks[ti].clips.push(clip);
    }
    Ok(OpOutcome::new("Importar subtítulos", created))
}

fn remove_ranges(tl: &mut Timeline, track_id: Uuid, ranges: Vec<(Frame, Frame)>, label: Option<String>, ctx: &Ctx) -> Result<OpOutcome> {
    let ti = track_index(tl, track_id)?;
    ensure_unlocked(&tl.tracks[ti])?;
    let mut ranges: Vec<(Frame, Frame)> = ranges.into_iter().filter(|(s, e)| e > s && *s >= 0).collect();
    // De derecha a izquierda: los desplazamientos no afectan a los tramos pendientes.
    ranges.sort_by_key(|r| std::cmp::Reverse(r.0));
    let mut removed = 0;
    for (s, e) in ranges {
        for at in [e, s] {
            let ids: Vec<Uuid> = tl.tracks[ti].clips.iter().filter(|c| c.start < at && at < c.end()).map(|c| c.id).collect();
            if !ids.is_empty() {
                split(tl, at, Some(ids), ctx)?;
            }
        }
        let inside: Vec<Uuid> = tl.tracks[ti].clips.iter().filter(|c| c.start >= s && c.end() <= e).map(|c| c.id).collect();
        if inside.is_empty() {
            continue;
        }
        delete_clips(tl, &inside, true)?;
        removed += 1;
    }
    if removed == 0 {
        return err("No había nada que quitar en esos tramos.");
    }
    Ok(OpOutcome { label: label.unwrap_or_else(|| "Quitar tramos".into()), selection: vec![] })
}
