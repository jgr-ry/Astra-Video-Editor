//! Línea de tiempo multipista.
//!
//! Las posiciones en la línea de tiempo son fotogramas enteros del proyecto
//! (`Frame`) y los puntos de entrada en el origen son microsegundos enteros.
//! Toda la aritmética es entera y exacta: dividir o recortar nunca acumula
//! errores de redondeo.
//!
//! Invariantes (comprobadas por [`Timeline::validate`] tras cada operación):
//! - los clips de una pista están ordenados y no se solapan;
//! - toda duración es positiva y ningún clip empieza antes del fotograma 0;
//! - un clip nunca pide más material del que tiene su medio;
//! - los clips de vídeo e imagen van en pistas de vídeo y los de audio en pistas de audio.

pub mod ops;
pub mod speed;
pub mod style;
#[cfg(test)]
mod tests;

use crate::media::{MediaItem, MediaKind};
use crate::rational::Rational;
use crate::{AstraError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use style::{Look, TextSpec, Transition};
use uuid::Uuid;

pub type Frame = i64;

/// Duración predeterminada de una imagen fija al colocarla (segundos).
pub const DEFAULT_IMAGE_SECONDS: i64 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    /// Pistas de vídeo y audio. Entre las de vídeo, el índice mayor se dibuja encima.
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<Marker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TrackHeight {
    Small,
    #[default]
    Medium,
    Large,
}

fn unit_gain() -> f64 {
    1.0
}

fn is_unit_gain(v: &f64) -> bool {
    *v == 1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: Uuid,
    pub kind: TrackKind,
    pub name: String,
    #[serde(default)]
    pub locked: bool,
    /// Pista de vídeo oculta (no se ve ni se exporta).
    #[serde(default)]
    pub hidden: bool,
    /// Sin sonido (pistas de audio, y el audio de los clips de una pista de vídeo).
    #[serde(default)]
    pub muted: bool,
    /// Ganancia lineal de toda la pista (1 = sin cambio), además de la de cada clip.
    #[serde(default = "unit_gain", skip_serializing_if = "is_unit_gain")]
    pub volume: f64,
    /// Solo: si alguna pista está en solo, solo suenan las que lo están.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
    #[serde(default)]
    pub height: TrackHeight,
    #[serde(default)]
    pub clips: Vec<Clip>,
    /// Transiciones entre clips seguidos de esta pista.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum ClipSource {
    Media {
        #[serde(rename = "mediaId")]
        media_id: Uuid,
    },
    /// Texto generado por Astra (títulos, rótulos). Se comporta como una imagen.
    Text { text: TextSpec },
    /// Fondo de color o degradado generado por Astra.
    Fill { fill: style::Fill },
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: Uuid,
    pub source: ClipSource,
    /// Primer fotograma en la línea de tiempo.
    pub start: Frame,
    /// Duración en fotogramas (> 0).
    pub duration: Frame,
    /// Punto de entrada en el medio de origen, en microsegundos.
    #[serde(default)]
    pub source_in_us: i64,
    /// Velocidad de reproducción (1 = normal). Se editará en la fase 4.
    #[serde(default = "one")]
    pub speed: f64,
    /// Clips vinculados (vídeo y su audio separado) comparten este identificador.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_id: Option<Uuid>,
    /// Un clip desactivado sigue en la línea de tiempo pero no se ve ni se oye.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Sin sonido (el audio de un vídeo, o un clip de audio).
    #[serde(default)]
    pub muted: bool,
    /// El audio de este vídeo se separó en un clip de audio vinculado.
    #[serde(default)]
    pub audio_detached: bool,
    /// Ganancia lineal (1 = 0 dB).
    #[serde(default = "one")]
    pub volume: f64,
    /// Fundidos del sonido, en fotogramas.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub audio_fade_in: Frame,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub audio_fade_out: Frame,
    /// Encuadre, transformación, opacidad, color y animaciones.
    #[serde(default, skip_serializing_if = "Look::is_neutral")]
    pub look: Look,
    /// Fotograma congelado: muestra siempre el fotograma de `source_in_us`, sin sonido.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub freeze: bool,
    /// Ecualización del sonido.
    #[serde(default, skip_serializing_if = "is_no_eq")]
    pub eq: style::EqPreset,
    /// Curva de velocidad (rampa); `speed` es entonces la velocidad media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_curve: Option<speed::SpeedCurve>,
    /// Efecto de voz (eco o reverberación).
    #[serde(default, skip_serializing_if = "is_no_voice")]
    pub voice: style::VoiceFx,
}

fn is_no_voice(v: &style::VoiceFx) -> bool {
    *v == style::VoiceFx::None
}

/// Mayor `n ≥ 0` con `ok(n)` (suponiendo que `ok` es cierto hasta un punto y falso después).
fn largest(ok: impl Fn(i64) -> bool) -> i64 {
    if !ok(0) {
        return 0;
    }
    let mut hi = 1i64;
    while ok(hi) && hi < (1 << 40) {
        hi *= 2;
    }
    let mut lo = hi / 2;
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if ok(hi) {
        hi
    } else {
        lo
    }
}

fn is_no_eq(e: &style::EqPreset) -> bool {
    *e == style::EqPreset::None
}

fn is_zero(v: &Frame) -> bool {
    *v == 0
}

impl Clip {
    pub fn end(&self) -> Frame {
        self.start + self.duration
    }

    /// Medio de origen (`None` en clips generados, como los textos).
    pub fn media_id(&self) -> Option<Uuid> {
        match &self.source {
            ClipSource::Media { media_id } => Some(*media_id),
            ClipSource::Text { .. } | ClipSource::Fill { .. } => None,
        }
    }

    /// Material de origen (µs) que avanza el clip en `frames` fotogramas
    /// (cero en un fotograma congelado).
    pub fn source_advance(&self, tb: TimeBase, frames: Frame) -> i64 {
        if self.freeze {
            0
        } else {
            tb.source_span_us(frames, self.speed)
        }
    }

    /// Punto del medio (µs) que se ve a `local` fotogramas del inicio del clip (con
    /// decimales; puede salirse del clip, en las transiciones). Tiene en cuenta la
    /// curva de velocidad; sin ella, avanza a la velocidad del clip.
    pub fn source_at(&self, tb: TimeBase, local: f64) -> f64 {
        if self.freeze {
            return self.source_in_us as f64;
        }
        let frame_us = tb.frames_to_us(1_000_000) as f64 / 1e6;
        match &self.speed_curve {
            Some(c) if self.duration > 0 => speed::source_us(c, tb, self.source_in_us, self.duration, self.speed, local),
            _ => self.source_in_us as f64 + local * frame_us * self.speed,
        }
    }

    /// Fotograma (desde el inicio del clip, con decimales) en el que se ve el punto que
    /// está `offset_us` después del punto de entrada: la inversa de `source_at`.
    pub fn local_at_source(&self, tb: TimeBase, offset_us: f64) -> f64 {
        let frame_us = tb.frames_to_us(1_000_000) as f64 / 1e6;
        if self.freeze || self.speed <= 0.0 {
            return 0.0;
        }
        if self.speed_curve.is_none() || self.duration <= 0 {
            return offset_us / (frame_us * self.speed);
        }
        // La curva siempre avanza: se acota y se busca por bisección.
        let target = self.source_in_us as f64 + offset_us;
        let d = self.duration as f64;
        let (mut lo, mut hi) = (-d, 2.0 * d);
        while self.source_at(tb, lo) > target {
            lo -= d;
        }
        while self.source_at(tb, hi) < target {
            hi += d;
        }
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if self.source_at(tb, mid) < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) / 2.0
    }

    /// Velocidad instantánea a `local` fotogramas del inicio (la media sin curva).
    pub fn speed_at(&self, local: f64) -> f64 {
        match &self.speed_curve {
            Some(c) if self.duration > 0 => self.speed * c.relative_speed(local / self.duration as f64),
            _ => self.speed,
        }
    }

    /// Fotogramas que el clip puede alargarse por el principio sin pedir material
    /// anterior al inicio del medio (con curva, a la velocidad que tenga allí).
    pub fn room_before(&self, tb: TimeBase) -> Frame {
        if self.freeze {
            return Frame::MAX / 4;
        }
        if self.speed_curve.is_none() {
            return tb.us_to_frames_floor((self.source_in_us as f64 / self.speed).floor() as i64);
        }
        largest(|e| self.source_at(tb, -(e as f64)) >= -0.5)
    }

    /// Fotogramas que el clip puede alargarse por el final sin pasarse de `total_us`.
    pub fn room_after(&self, tb: TimeBase, total_us: i64) -> Frame {
        if self.freeze {
            return Frame::MAX / 4;
        }
        if self.speed_curve.is_none() {
            let end = self.source_in_us + self.source_advance(tb, self.duration);
            return tb.us_to_frames_floor(((total_us - end).max(0) as f64 / self.speed).floor() as i64);
        }
        let d = self.duration as f64;
        largest(|e| self.source_at(tb, d + e as f64) <= total_us as f64 + 0.5)
    }

    /// Conserva solo el tramo `[a, b)` del clip (en fotogramas desde su inicio, puede
    /// salirse por los lados): ajusta el punto de entrada, la duración y, con curva de
    /// velocidad, su ventana y la velocidad media, para que el contenido no se mueva.
    /// No cambia `start` (lo decide quien llama).
    pub fn reshape(&mut self, tb: TimeBase, a: Frame, b: Frame) {
        if self.freeze {
            self.duration = b - a;
            return;
        }
        match self.speed_curve {
            Some(c) if self.duration > 0 => {
                let d = self.duration as f64;
                let (sa, sb) = (self.source_at(tb, a as f64), self.source_at(tb, b as f64));
                self.speed_curve = Some(c.window(a as f64 / d, b as f64 / d));
                self.source_in_us = sa.round() as i64;
                let span_us = tb.frames_to_us(b - a) as f64;
                if span_us > 0.0 {
                    self.speed = (sb - sa) / span_us;
                }
            }
            _ => self.source_in_us += self.source_advance(tb, a),
        }
        self.duration = b - a;
    }

    pub fn text(&self) -> Option<&TextSpec> {
        match &self.source {
            ClipSource::Text { text } => Some(text),
            _ => None,
        }
    }

    pub fn fill(&self) -> Option<&style::Fill> {
        match &self.source {
            ClipSource::Fill { fill } => Some(fill),
            _ => None,
        }
    }

    pub fn covers(&self, frame: Frame) -> bool {
        frame >= self.start && frame < self.end()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: Uuid,
    pub frame: Frame,
    #[serde(default)]
    pub name: String,
    /// Color en formato `#rrggbb`.
    #[serde(default = "default_marker_color")]
    pub color: String,
}

fn default_marker_color() -> String {
    "#f2b53d".into()
}

/// Lo que la línea de tiempo necesita saber de cada medio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaLimits {
    pub kind: MediaKind,
    /// Duración en microsegundos (`None` en imágenes: se pueden alargar sin límite).
    pub duration_us: Option<i64>,
    pub has_audio: bool,
}

impl MediaLimits {
    /// Límites de un clip generado (texto): como una imagen, sin sonido.
    pub const GENERATED: MediaLimits = MediaLimits { kind: MediaKind::Image, duration_us: None, has_audio: false };

    pub fn of(m: &MediaItem) -> Self {
        Self {
            kind: m.kind,
            duration_us: if m.kind == MediaKind::Image { None } else { m.info.duration.map(|d| (d * 1_000_000.0).round() as i64) },
            has_audio: m.info.audio.is_some(),
        }
    }

    pub fn track_kind(&self) -> TrackKind {
        if self.kind == MediaKind::Audio {
            TrackKind::Audio
        } else {
            TrackKind::Video
        }
    }
}

pub type MediaLookup = HashMap<Uuid, MediaLimits>;

pub fn media_lookup(media: &[MediaItem]) -> MediaLookup {
    media.iter().map(|m| (m.id, MediaLimits::of(m))).collect()
}

/// Conversión entre fotogramas del proyecto y microsegundos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeBase {
    pub rate: Rational,
}

impl TimeBase {
    pub fn new(rate: Rational) -> Self {
        Self { rate }
    }

    /// Microsegundos que dura `frames` fotogramas (redondeado al microsegundo).
    pub fn frames_to_us(&self, frames: Frame) -> i64 {
        let num = frames as i128 * 1_000_000 * self.rate.den as i128;
        let den = self.rate.num as i128;
        ((num + den / 2).div_euclid(den)) as i64
    }

    /// Fotogramas completos que caben en `us` microsegundos.
    pub fn us_to_frames_floor(&self, us: i64) -> Frame {
        let num = us as i128 * self.rate.num as i128;
        let den = 1_000_000i128 * self.rate.den as i128;
        // Tolerancia de 1 µs para no perder un fotograma por redondeos previos.
        ((num + self.rate.num as i128).div_euclid(den)) as i64
    }

    /// Fotograma más cercano a `us` microsegundos.
    pub fn us_to_frames_round(&self, us: i64) -> Frame {
        let num = us as i128 * self.rate.num as i128;
        let den = 1_000_000i128 * self.rate.den as i128;
        ((num + den / 2).div_euclid(den)) as i64
    }

    pub fn seconds_to_frames(&self, seconds: i64) -> Frame {
        self.us_to_frames_floor(seconds * 1_000_000)
    }

    /// Material de origen (µs) que consume un clip de `frames` fotogramas a `speed`.
    pub fn source_span_us(&self, frames: Frame, speed: f64) -> i64 {
        (self.frames_to_us(frames) as f64 * speed).round() as i64
    }
}

impl Timeline {
    /// Línea de tiempo inicial: una pista de vídeo y una de audio, como en los
    /// editores para principiantes. Se pueden añadir más en cualquier momento.
    pub fn with_default_tracks() -> Self {
        Self {
            tracks: vec![
                Track::new(TrackKind::Video, "Vídeo 1"),
                Track::new(TrackKind::Audio, "Audio 1"),
            ],
            markers: Vec::new(),
        }
    }

    pub fn track(&self, id: Uuid) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: Uuid) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    /// Pistas de un tipo, de abajo arriba (V1, V2…) o de arriba abajo (A1, A2…).
    pub fn tracks_of(&self, kind: TrackKind) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.kind == kind)
    }

    /// Pista y clip de un identificador de clip.
    pub fn find_clip(&self, clip_id: Uuid) -> Option<(&Track, &Clip)> {
        self.tracks
            .iter()
            .find_map(|t| t.clips.iter().find(|c| c.id == clip_id).map(|c| (t, c)))
    }

    pub fn find_clip_mut(&mut self, clip_id: Uuid) -> Option<&mut Clip> {
        self.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()).find(|c| c.id == clip_id)
    }

    pub fn clips(&self) -> impl Iterator<Item = &Clip> {
        self.tracks.iter().flat_map(|t| t.clips.iter())
    }

    /// Fotograma siguiente al último clip (la duración de la secuencia).
    pub fn duration(&self) -> Frame {
        self.clips().map(Clip::end).max().unwrap_or(0)
    }

    /// Clips vinculados con `clip_id` (incluido él mismo).
    pub fn linked_ids(&self, clip_id: Uuid) -> Vec<Uuid> {
        match self.find_clip(clip_id).and_then(|(_, c)| c.link_id) {
            Some(link) => self.clips().filter(|c| c.link_id == Some(link)).map(|c| c.id).collect(),
            None => vec![clip_id],
        }
    }

    /// Amplía una lista de clips con sus vinculados, sin repetir.
    pub fn with_linked(&self, ids: &[Uuid]) -> Vec<Uuid> {
        let mut out: Vec<Uuid> = Vec::new();
        for id in ids {
            for l in self.linked_ids(*id) {
                if !out.contains(&l) {
                    out.push(l);
                }
            }
        }
        out
    }

    /// Medios que aparecen en la línea de tiempo y cuántas veces.
    pub fn media_usage(&self) -> HashMap<Uuid, usize> {
        let mut usage = HashMap::new();
        for id in self.clips().filter_map(Clip::media_id) {
            *usage.entry(id).or_insert(0) += 1;
        }
        usage
    }

    /// Ordena clips, retira vínculos huérfanos. Se llama tras cada operación.
    pub fn normalize(&mut self) {
        for t in &mut self.tracks {
            t.clips.sort_by_key(|c| (c.start, c.id));
        }
        let mut counts: HashMap<Uuid, usize> = HashMap::new();
        for c in self.clips() {
            if let Some(l) = c.link_id {
                *counts.entry(l).or_insert(0) += 1;
            }
        }
        for c in self.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
            if c.link_id.is_some_and(|l| counts.get(&l).copied().unwrap_or(0) < 2) {
                c.link_id = None;
                if c.audio_detached {
                    // El audio separado ya no existe: el vídeo recupera su sonido.
                    c.audio_detached = false;
                }
            }
        }
        // Las transiciones solo existen entre dos clips que siguen juntos en la
        // misma pista; su duración se ajusta si los clips se han acortado.
        for t in &mut self.tracks {
            let clips = &t.clips;
            t.transitions.retain_mut(|tr| {
                let l = clips.iter().find(|c| c.id == tr.left);
                let r = clips.iter().find(|c| c.id == tr.right);
                match (l, r) {
                    (Some(l), Some(r)) if l.end() == r.start => {
                        // En las pistas de audio solo hay fundidos cruzados.
                        if t.kind == TrackKind::Audio {
                            tr.kind = style::TransitionKind::Dissolve;
                        }
                        let max = 2 * l.duration.min(r.duration);
                        tr.frames = tr.frames.min(max);
                        tr.frames >= 2
                    }
                    _ => false,
                }
            });
            // Un único corte, una única transición.
            let mut seen = std::collections::HashSet::new();
            t.transitions.retain(|tr| seen.insert(tr.left));
        }
        self.markers.sort_by_key(|m| (m.frame, m.id));
    }

    /// Convierte posiciones y duraciones al cambiar la frecuencia del proyecto,
    /// conservando los tiempos reales (un clip en el segundo 10 sigue en el segundo 10).
    pub fn retime(&mut self, from: TimeBase, to: TimeBase, media: &MediaLookup) {
        if from.rate == to.rate {
            return;
        }
        let conv = |f: Frame| to.us_to_frames_round(from.frames_to_us(f));
        let ratio = to.rate.as_f64() / from.rate.as_f64();
        for c in self.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
            let (s, e) = (conv(c.start), conv(c.end()));
            c.start = s;
            c.duration = (e - s).max(1);
            // Una imagen congelada no consume material: no se limita a lo que queda del medio.
            if !c.freeze {
                if let Some(total) = c.media_id().and_then(|id| media.get(&id)).and_then(|l| l.duration_us) {
                    if c.speed_curve.is_some() {
                        // Con curva se recorta conservando su trozo de curva.
                        let max = (c.local_at_source(to, (total - c.source_in_us).max(0) as f64).floor() as Frame).max(1);
                        if max < c.duration {
                            c.reshape(to, 0, max);
                        }
                    } else {
                        let max = to.us_to_frames_floor((((total - c.source_in_us).max(0)) as f64 / c.speed).floor() as i64).max(1);
                        c.duration = c.duration.min(max);
                    }
                }
            }
            // Fundidos, animaciones y fotogramas clave conservan su duración real.
            let d = |f: i64| (f as f64 * ratio).round() as i64;
            c.look.fade_in = d(c.look.fade_in);
            c.look.fade_out = d(c.look.fade_out);
            c.look.anim_in.frames = d(c.look.anim_in.frames);
            c.look.anim_out.frames = d(c.look.anim_out.frames);
            c.audio_fade_in = d(c.audio_fade_in);
            c.audio_fade_out = d(c.audio_fade_out);
            c.look.keyframes.rescale(ratio);
        }
        for t in &mut self.tracks {
            for tr in &mut t.transitions {
                tr.frames = ((tr.frames as f64 * ratio).round() as i64).max(2);
            }
        }
        for m in &mut self.markers {
            m.frame = conv(m.frame);
        }
        self.normalize();
    }

    /// Comprueba todas las invariantes. Las operaciones fallan (y se deshacen)
    /// si dejarían la línea de tiempo en un estado inválido.
    pub fn validate(&self, media: &MediaLookup, tb: TimeBase) -> Result<()> {
        let bad = |m: String| Err(AstraError::InvalidInput(m));
        if !self.tracks.iter().any(|t| t.kind == TrackKind::Video) {
            return bad("La línea de tiempo necesita al menos una pista de vídeo.".into());
        }
        for t in &self.tracks {
            let mut prev_end = 0;
            for (i, c) in t.clips.iter().enumerate() {
                if c.duration <= 0 {
                    return bad(format!("Clip sin duración en «{}».", t.name));
                }
                if c.start < 0 {
                    return bad("Un clip no puede empezar antes del inicio de la línea de tiempo.".into());
                }
                if i > 0 && c.start < prev_end {
                    return bad(format!("Dos clips se solapan en «{}».", t.name));
                }
                prev_end = c.end();
                if c.source_in_us < 0 || !(c.speed > 0.0 && c.speed.is_finite()) {
                    return bad("Punto de entrada o velocidad no válidos.".into());
                }
                let limits = match c.media_id() {
                    Some(id) => match media.get(&id) {
                        Some(l) => *l,
                        None => return bad("Un clip hace referencia a un medio que no está en el proyecto.".into()),
                    },
                    None => MediaLimits::GENERATED,
                };
                if let Err(m) = c.look.validate() {
                    return bad(m);
                }
                if c.audio_fade_in < 0 || c.audio_fade_out < 0 {
                    return bad("Los fundidos no pueden ser negativos.".into());
                }
                // En pistas de audio vale cualquier medio con sonido (también el audio
                // separado de un vídeo); en las de vídeo, vídeos e imágenes.
                let fits = match t.kind {
                    TrackKind::Audio => limits.has_audio,
                    TrackKind::Video => limits.kind != MediaKind::Audio,
                };
                if !fits {
                    return bad(format!("Este tipo de medio no puede ir en la pista «{}».", t.name));
                }
                if let Some(curve) = &c.speed_curve {
                    let (lo, hi) = curve.range();
                    let window_ok = curve.from.is_finite() && curve.to.is_finite() && curve.to > curve.from && curve.from.abs() < 1e6 && curve.to.abs() < 1e6;
                    if !window_ok || !lo.is_finite() || !hi.is_finite() || lo * c.speed < 0.05 || hi * c.speed > 32.0 {
                        return bad("La curva de velocidad deja el clip demasiado lento o demasiado rápido.".into());
                    }
                }
                if let Some(total) = limits.duration_us {
                    // Margen de medio fotograma por la conversión fotogramas ↔ µs.
                    let slack = tb.frames_to_us(1) / 2 + 1;
                    if c.source_in_us + c.source_advance(tb, c.duration) > total + slack {
                        return bad("El clip es más largo que su medio de origen.".into());
                    }
                }
            }
        }
        Ok(())
    }
}

impl Track {
    pub fn new(kind: TrackKind, name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            kind,
            name: name.into(),
            locked: false,
            hidden: false,
            muted: false,
            volume: 1.0,
            solo: false,
            height: TrackHeight::Medium,
            clips: Vec::new(),
            transitions: Vec::new(),
        }
    }

    /// Clip que ocupa el fotograma indicado.
    pub fn clip_at(&self, frame: Frame) -> Option<&Clip> {
        self.clips.iter().find(|c| c.covers(frame))
    }

    /// `true` si el tramo `[start, end)` está libre.
    pub fn is_free(&self, start: Frame, end: Frame, ignore: &[Uuid]) -> bool {
        self.clips.iter().all(|c| ignore.contains(&c.id) || c.end() <= start || c.start >= end)
    }
}

#[cfg(test)]
mod timebase_tests {
    use super::*;

    #[test]
    fn frame_microsecond_conversion_is_exact_for_common_rates() {
        let ntsc = TimeBase::new(Rational::new(30000, 1001).unwrap());
        assert_eq!(ntsc.frames_to_us(30), 1_001_000);
        assert_eq!(ntsc.us_to_frames_floor(1_001_000), 30);
        for f in [0, 1, 29, 1799, 107_892] {
            assert_eq!(ntsc.us_to_frames_floor(ntsc.frames_to_us(f)), f, "ida y vuelta de {f}");
        }
        let pal = TimeBase::new(Rational::integer(25));
        assert_eq!(pal.frames_to_us(25), 1_000_000);
        assert_eq!(pal.seconds_to_frames(5), 125);
    }
}
