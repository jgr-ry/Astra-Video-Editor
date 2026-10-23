//! Operaciones de edición sobre la línea de tiempo.
//!
//! Cada operación es un valor serializable que envía la interfaz. Se aplica
//! dentro de `Session::mutate`, así que cada una es un paso de deshacer y, si
//! falla o deja la línea de tiempo inválida, el proyecto queda intacto.
//!
//! Las operaciones interactivas (recortar, roll, slip) se ajustan a los límites
//! (material disponible, clips vecinos) en lugar de fallar, igual que al
//! arrastrar con el ratón.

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
    },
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
    },
    MoveTrack { track_id: Uuid, index: usize },
    AddMarker { frame: Frame, #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String> },
    UpdateMarker { marker_id: Uuid, #[serde(default)] frame: Option<Frame>, #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String> },
    RemoveMarker { marker_id: Uuid },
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
    fn limits(&self, id: Uuid) -> Result<MediaLimits> {
        self.media
            .get(&id)
            .copied()
            .ok_or_else(|| AstraError::UnknownId(id.to_string()))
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
        TimelineOp::SetClipProps { clip_ids, enabled, muted, volume, audio_detached } => {
            set_props(tl, &clip_ids, enabled, muted, volume, audio_detached)?
        }
        TimelineOp::SeparateAudio { clip_ids } => separate_audio(tl, &clip_ids, ctx)?,
        TimelineOp::Link { clip_ids } => link(tl, &clip_ids)?,
        TimelineOp::Unlink { clip_ids } => unlink(tl, &clip_ids)?,
        TimelineOp::AddTrack { kind, index } => {
            let id = add_track(tl, kind, index);
            OpOutcome::new("Añadir pista", vec![id])
        }
        TimelineOp::RemoveTrack { track_id } => remove_track(tl, track_id)?,
        TimelineOp::UpdateTrack { track_id, name, locked, hidden, muted, height } => {
            update_track(tl, track_id, name, locked, hidden, muted, height)?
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
    c.source_in_us += tb.source_span_us(consumed, c.speed);
    c.duration -= consumed;
    c.start = new_start;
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
            c.duration = start - cs;
            c.link_id = None;
            result.push(c);
            result.push(right);
        } else if cs < start {
            c.duration = start - cs;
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

/// Inserta un hueco de `amount` fotogramas en `at` (parte el clip que lo cruce).
fn ripple_insert(track: &mut Track, at: Frame, amount: Frame, tb: TimeBase) {
    if amount <= 0 {
        return;
    }
    let mut extra = Vec::new();
    for c in &mut track.clips {
        if c.start < at && c.end() > at {
            let mut right = c.clone();
            right.id = Uuid::new_v4();
            right.link_id = None;
            cut_head(&mut right, at, tb);
            c.duration = at - c.start;
            c.link_id = None;
            extra.push(right);
        }
    }
    track.clips.extend(extra);
    for c in &mut track.clips {
        if c.start >= at {
            c.start += amount;
        }
    }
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
        let limits = ctx.limits(item.media_id)?;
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
            PlaceMode::Insert => ripple_insert(&mut tl.tracks[ti], start, duration, ctx.tb),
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

    // Destino de cada clip (se crean pistas si se arrastra más allá de la última).
    let mut placed: Vec<(Uuid, Clip)> = Vec::new();
    for (ti, mut c) in taken {
        let kind = tl.tracks[ti].kind;
        let dest_id = if kind == shift_kind && shift != 0 {
            let list = kind_tracks(tl, kind);
            let pos = list.iter().position(|x| *x == ti).unwrap() as i64 + shift;
            while pos as usize >= kind_tracks(tl, kind).len() {
                add_track(tl, kind, None);
            }
            tl.tracks[kind_tracks(tl, kind)[pos as usize]].id
        } else {
            tl.tracks[ti].id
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
    for (dest, c) in placed {
        let i = track_index(tl, dest)?;
        tl.tracks[i].clips.push(c);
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
        let lim = ctx.limits(c.media_id())?;
        match edge {
            Edge::Start => {
                hi = hi.min(c.end() - 1);
                if lim.duration_us.is_some() {
                    // No se puede retroceder más allá del principio del material.
                    let back = ctx.tb.us_to_frames_floor((c.source_in_us as f64 / c.speed).floor() as i64);
                    lo = lo.max(c.start - back);
                }
                lo = lo.max(0);
                if !ripple {
                    let prev_end = t.clips.iter().filter(|o| o.end() <= c.start && o.id != c.id).map(Clip::end).max().unwrap_or(0);
                    lo = lo.max(prev_end);
                }
            }
            Edge::End => {
                lo = lo.max(c.start + 1);
                if let Some(max) = ctx.max_frames(&lim, c.source_in_us, c.speed) {
                    hi = hi.min(c.start + max);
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
    for id in &group {
        let (t, c) = tl.find_clip(*id).expect("existe");
        let ti = track_index(tl, t.id)?;
        let c = c.clone();
        match edge {
            Edge::Start => {
                let delta = target - c.start; // > 0 acorta, < 0 alarga
                if ripple {
                    // El clip conserva su posición; lo que viene detrás se desplaza.
                    let after = following_with_links(tl, ti, c.end());
                    let clip = tl.find_clip_mut(*id).expect("existe");
                    clip.source_in_us = (clip.source_in_us + ctx.tb.source_span_us(delta, clip.speed)).max(0);
                    clip.duration -= delta;
                    let after: HashSet<Uuid> = after.into_iter().filter(|x| !group.contains(x)).collect();
                    shift_clips(tl, &after, -delta)?;
                } else {
                    let clip = tl.find_clip_mut(*id).expect("existe");
                    clip.source_in_us = (clip.source_in_us + ctx.tb.source_span_us(delta, clip.speed)).max(0);
                    clip.duration -= delta;
                    clip.start = target;
                }
            }
            Edge::End => {
                let delta = target - c.end();
                if ripple {
                    let after: HashSet<Uuid> = following_with_links(tl, ti, c.end()).into_iter().filter(|x| !group.contains(x)).collect();
                    if delta > 0 {
                        shift_clips(tl, &after, delta)?;
                        tl.find_clip_mut(*id).expect("existe").duration += delta;
                    } else {
                        tl.find_clip_mut(*id).expect("existe").duration += delta;
                        shift_clips(tl, &after, delta)?;
                    }
                } else {
                    tl.find_clip_mut(*id).expect("existe").duration += delta;
                }
            }
        }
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
        left.duration = frame - left.start;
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
        hi = hi.min(total - c.source_in_us - ctx.tb.source_span_us(c.duration, c.speed));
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
    let ll = ctx.limits(lc.media_id())?;
    let rl = ctx.limits(rc.media_id())?;
    let mut lo = lc.start + 1;
    let mut hi = rc.end() - 1;
    if let Some(max) = ctx.max_frames(&ll, lc.source_in_us, lc.speed) {
        hi = hi.min(lc.start + max);
    }
    if rl.duration_us.is_some() {
        let back = ctx.tb.us_to_frames_floor((rc.source_in_us as f64 / rc.speed).floor() as i64);
        lo = lo.max(point - back);
    }
    if lo > hi {
        return err("No se puede mover este punto de edición.");
    }
    let f = frame.clamp(lo, hi);
    let delta = f - point;
    let l = tl.find_clip_mut(left).expect("existe");
    l.duration += delta;
    let r = tl.find_clip_mut(right).expect("existe");
    r.start += delta;
    r.duration -= delta;
    r.source_in_us = (r.source_in_us + ctx.tb.source_span_us(delta, r.speed)).max(0);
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

fn set_props(
    tl: &mut Timeline,
    ids: &[Uuid],
    enabled: Option<bool>,
    muted: Option<bool>,
    volume: Option<f64>,
    audio_detached: Option<bool>,
) -> Result<OpOutcome> {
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
        }
    }
    let label = match (enabled, muted, volume) {
        (Some(true), _, _) => "Activar clip",
        (Some(false), _, _) => "Desactivar clip",
        (_, Some(true), _) => "Silenciar clip",
        (_, Some(false), _) => "Activar sonido del clip",
        (_, _, Some(_)) => "Cambiar volumen",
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

fn update_track(
    tl: &mut Timeline,
    track_id: Uuid,
    name: Option<String>,
    locked: Option<bool>,
    hidden: Option<bool>,
    muted: Option<bool>,
    height: Option<TrackHeight>,
) -> Result<OpOutcome> {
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
