// Cálculos de la línea de tiempo en la interfaz (funciones puras, probadas).
// Las reglas de límites reflejan las de crates/astra-core/src/timeline/ops.rs
// para que lo que se ve al arrastrar coincida con lo que aplica el núcleo.

import type { Fill, Clip, Frame, MediaItem, Rational, TextSpec, Timeline, Track, TrackHeight, TrackKind, TransitionKind, Uuid } from "./types";
import { curveRoomAfter, curveRoomBefore, sourceUsAt } from "./speed";

export const fpsOf = (r: Rational) => r.num / r.den;

export function framesToUs(frames: Frame, r: Rational): number {
  return Math.round((frames * 1_000_000 * r.den) / r.num);
}

export function usToFramesFloor(us: number, r: Rational): Frame {
  return Math.floor(((us + 1) * r.num) / (1_000_000 * r.den));
}

/** Segundo del medio de origen que se ve en el fotograma `frame` (centro del fotograma). */
export function sourceSecondsAt(clip: Clip, frame: number, r: Rational): number {
  if (clip.freeze) return clip.sourceInUs / 1e6;
  if (clip.speedCurve) return sourceUsAt(clip, frame - clip.start, r) / 1e6;
  return clip.sourceInUs / 1e6 + ((frame - clip.start) / fpsOf(r)) * clip.speed;
}

export const clipEnd = (c: Clip) => c.start + c.duration;

/** Medio de origen de un clip ("" en los clips generados, como los textos). */
export const mediaIdOf = (c: Clip): Uuid => (c.source.type === "media" ? c.source.mediaId : "");

/** Relleno de un clip de fondo. */
export const fillOf = (c: Clip): Fill | null => (c.source.type === "fill" ? c.source.fill : null);

/** Texto de un clip de texto. */
export const textOf = (c: Clip): TextSpec | null => (c.source.type === "text" ? c.source.text : null);

/** Duración del material del medio en µs (`null` en imágenes). */
export function mediaDurationUs(m: MediaItem | undefined): number | null {
  if (!m || m.kind === "image" || m.info.duration == null) return null;
  return Math.round(m.info.duration * 1e6);
}

/** Fotogramas máximos de un clip con su punto de entrada actual. */
export function maxFrames(clip: Clip, m: MediaItem | undefined, r: Rational): Frame | null {
  const total = mediaDurationUs(m);
  if (total == null) return null;
  if (clip.speedCurve && !clip.freeze) return clip.duration + curveRoomAfter(clip, total, r);
  return usToFramesFloor(Math.floor(Math.max(0, total - clip.sourceInUs) / clip.speed), r);
}

export function findClip(tl: Timeline, id: Uuid): { track: Track; clip: Clip } | null {
  for (const track of tl.tracks) {
    const clip = track.clips.find((c) => c.id === id);
    if (clip) return { track, clip };
  }
  return null;
}

export function linkedIds(tl: Timeline, ids: Uuid[]): Uuid[] {
  const out = new Set<Uuid>();
  for (const id of ids) {
    const found = findClip(tl, id);
    if (!found) continue;
    out.add(id);
    const link = found.clip.linkId;
    if (link) for (const t of tl.tracks) for (const c of t.clips) if (c.linkId === link) out.add(c.id);
  }
  return [...out];
}

export function timelineDuration(tl: Timeline): Frame {
  let end = 0;
  for (const t of tl.tracks) for (const c of t.clips) end = Math.max(end, clipEnd(c));
  return end;
}

/** Pistas en orden de pantalla: vídeo de arriba (V3, V2, V1) y después audio (A1, A2…). */
export function displayTracks(tl: Timeline): Track[] {
  const video = tl.tracks.filter((t) => t.kind === "video").reverse();
  const audio = tl.tracks.filter((t) => t.kind === "audio");
  return [...video, ...audio];
}

export function trackHeightPx(h: TrackHeight, kind: TrackKind): number {
  const base = { small: 40, medium: 58, large: 84 }[h];
  return kind === "audio" ? Math.round(base * 0.85) : base;
}

/** Puntos de edición (inicios y finales de clips) ordenados, para saltar entre ellos. */
export function editPoints(tl: Timeline): Frame[] {
  const set = new Set<Frame>([0]);
  for (const t of tl.tracks) for (const c of t.clips) {
    set.add(c.start);
    set.add(clipEnd(c));
  }
  return [...set].sort((a, b) => a - b);
}

export function nextEditPoint(tl: Timeline, from: Frame, dir: 1 | -1): Frame {
  const pts = editPoints(tl);
  if (dir > 0) return pts.find((p) => p > from) ?? from;
  for (let i = pts.length - 1; i >= 0; i--) if (pts[i]! < from) return pts[i]!;
  return 0;
}

// --- Imán --------------------------------------------------------------------

export interface SnapResult {
  frame: Frame;
  snappedTo: Frame | null;
}

/** Puntos a los que se pega lo que se arrastra (bordes de clips, cabezal, marcadores, inicio). */
export function snapPoints(tl: Timeline, playhead: Frame, exclude: Set<Uuid>, extra: Frame[] = []): Frame[] {
  const set = new Set<Frame>([0, playhead, ...extra]);
  for (const t of tl.tracks) for (const c of t.clips) {
    if (exclude.has(c.id)) continue;
    set.add(c.start);
    set.add(clipEnd(c));
  }
  for (const m of tl.markers) set.add(m.frame);
  return [...set];
}

/** Pega `frame` al punto más cercano dentro de `threshold` fotogramas. */
export function snap(frame: Frame, points: Frame[], threshold: Frame): SnapResult {
  let best: Frame | null = null;
  let dist = threshold + 1;
  for (const p of points) {
    const d = Math.abs(p - frame);
    if (d < dist) {
      dist = d;
      best = p;
    }
  }
  return best != null && dist <= threshold ? { frame: best, snappedTo: best } : { frame, snappedTo: null };
}

/**
 * Desplazamiento con imán para un grupo que se mueve: prueba a pegar el inicio
 * y el final de cada clip y elige el ajuste más pequeño.
 */
export function snapMove(clips: Clip[], delta: Frame, points: Frame[], threshold: Frame): { delta: Frame; snappedTo: Frame | null } {
  let best: { delta: Frame; snappedTo: Frame | null; dist: number } = { delta, snappedTo: null, dist: threshold + 1 };
  for (const c of clips) {
    for (const edge of [c.start + delta, clipEnd(c) + delta]) {
      for (const p of points) {
        const d = Math.abs(p - edge);
        if (d < best.dist) best = { delta: delta + (p - edge), snappedTo: p, dist: d };
      }
    }
  }
  return best.dist <= threshold ? { delta: best.delta, snappedTo: best.snappedTo } : { delta, snappedTo: null };
}

// --- Límites de recorte (igual que el núcleo) ----------------------------------

export function trimBounds(
  tl: Timeline,
  clipId: Uuid,
  edge: "start" | "end",
  ripple: boolean,
  media: Map<Uuid, MediaItem>,
  r: Rational,
): [Frame, Frame] {
  const found = findClip(tl, clipId);
  if (!found) return [0, 0];
  const group = linkedIds(tl, [clipId]).filter((id) => {
    const f = findClip(tl, id);
    return f && (edge === "start" ? f.clip.start === found.clip.start : clipEnd(f.clip) === clipEnd(found.clip));
  });
  let lo = -Infinity;
  let hi = Infinity;
  for (const id of group) {
    const { track, clip: c } = findClip(tl, id)!;
    const m = media.get(mediaIdOf(c));
    if (edge === "start") {
      hi = Math.min(hi, clipEnd(c) - 1);
      if (mediaDurationUs(m) != null) {
        const room = c.speedCurve && !c.freeze ? curveRoomBefore(c, r) : usToFramesFloor(Math.floor(c.sourceInUs / c.speed), r);
        lo = Math.max(lo, c.start - room);
      }
      lo = Math.max(lo, 0);
      if (!ripple) {
        const prev = Math.max(0, ...track.clips.filter((o) => o.id !== c.id && clipEnd(o) <= c.start).map(clipEnd));
        lo = Math.max(lo, prev);
      }
    } else {
      lo = Math.max(lo, c.start + 1);
      const max = maxFrames(c, m, r);
      if (max != null) hi = Math.min(hi, c.start + max);
      if (!ripple) {
        const next = Math.min(Infinity, ...track.clips.filter((o) => o.id !== c.id && o.start >= clipEnd(c)).map((o) => o.start));
        hi = Math.min(hi, next);
      }
    }
  }
  return [lo, hi];
}

// --- Reproducción ------------------------------------------------------------

export interface Layer {
  clip: Clip;
  track: Track;
  /** 0 = capa inferior. */
  z: number;
}

/** Capas de vídeo visibles en un fotograma, de abajo arriba. */
export function videoLayersAt(tl: Timeline, frame: Frame): Layer[] {
  const out: Layer[] = [];
  let z = 0;
  for (const track of tl.tracks) {
    if (track.kind !== "video") continue;
    z++;
    if (track.hidden) continue;
    const clip = track.clips.find((c) => c.enabled && frame >= c.start && frame < clipEnd(c));
    if (clip) out.push({ clip, track, z });
  }
  return out;
}

/** Clips que suenan en un fotograma (audio de vídeos no separados y clips de audio). */
/** Clip que suena, con el tramo en que suena (ampliado por los fundidos cruzados). */
export interface AudibleItem extends Layer {
  from: Frame;
  to: Frame;
  /** Fundidos cruzados con el clip anterior y el siguiente (pistas de audio). */
  xIn: TransitionWindow | null;
  xOut: TransitionWindow | null;
}

/** Clips que suenan en `frame` (igual que render/plan.rs): en las pistas de audio,
 *  las transiciones son fundidos cruzados y el clip suena también en la parte de la
 *  transición que queda fuera de él; en las de vídeo, el sonido no se alarga. */
export function audibleClipsAt(tl: Timeline, frame: Frame, media: Map<Uuid, MediaItem>, lookahead = 0): AudibleItem[] {
  const out: AudibleItem[] = [];
  let z = 0;
  // Con alguna pista en solo, solo suenan las pistas en solo (igual que render/plan.rs).
  const anySolo = tl.tracks.some((t) => t.solo);
  for (const track of tl.tracks) {
    z++;
    if (track.muted || (anySolo && !track.solo)) continue;
    const ext = track.kind === "audio" ? transitionExtents(track) : null;
    for (const clip of track.clips) {
      if (!clip.enabled || clip.muted) continue;
      const e = ext?.get(clip.id);
      const from = clip.start - (e?.pre ?? 0);
      const to = clipEnd(clip) + (e?.post ?? 0);
      if (frame < from - lookahead || frame >= to) continue;
      if (track.kind === "video") {
        const m = media.get(mediaIdOf(clip));
        if (clip.audioDetached || !m?.info.audio || m.kind !== "video") continue;
      }
      out.push({ clip, track, z, from, to, xIn: e?.trIn ?? null, xOut: e?.trOut ?? null });
    }
  }
  return out;
}

/** Cuánto se alarga cada clip de una pista por sus transiciones y con qué ventanas. */
function transitionExtents(track: Track) {
  const ext = new Map<Uuid, { pre: number; post: number; trIn: TransitionWindow | null; trOut: TransitionWindow | null }>();
  const get = (id: Uuid) => ext.get(id) ?? (ext.set(id, { pre: 0, post: 0, trIn: null, trOut: null }), ext.get(id)!);
  for (const tr of track.transitions ?? []) {
    const left = track.clips.find((c) => c.id === tr.left);
    if (!left) continue;
    const before = Math.floor(tr.frames / 2);
    const w: TransitionWindow = { id: tr.id, kind: tr.kind, start: clipEnd(left) - before, frames: tr.frames };
    const l = get(tr.left);
    l.post = tr.frames - before;
    l.trOut = w;
    const r = get(tr.right);
    r.pre = before;
    r.trIn = w;
  }
  return ext;
}

/** Clips que empiezan en `(frame, frame + lookahead]` (para precargarlos). */
export function upcomingClips(tl: Timeline, frame: Frame, lookahead: Frame): Clip[] {
  const out: Clip[] = [];
  for (const t of tl.tracks) for (const c of t.clips) if (c.enabled && c.start > frame && c.start <= frame + lookahead) out.push(c);
  return out;
}

// --- Capas visuales con transiciones (igual que render/plan.rs) ------------------

export interface TransitionWindow {
  id: Uuid;
  kind: TransitionKind;
  start: Frame;
  frames: Frame;
}

/** Avance (0–1) de una transición en el fotograma `f`, o `null` si no está activa. */
export function windowProgress(w: TransitionWindow | null, f: number): number | null {
  if (!w || f < w.start || f >= w.start + w.frames) return null;
  return (f - w.start) / w.frames + 0.5 / w.frames;
}

export interface VisualItem {
  clip: Clip;
  track: Track;
  /** Orden de apilado: pista (de abajo arriba) y, dentro de ella, orden de aparición. */
  trackZ: number;
  order: number;
  /** Tramo visible, ampliado por las transiciones. */
  from: Frame;
  to: Frame;
  trIn: TransitionWindow | null;
  trOut: TransitionWindow | null;
}

/** Todos los clips visibles de la línea de tiempo con sus transiciones. */
export function visualItems(tl: Timeline): VisualItem[] {
  const out: VisualItem[] = [];
  let z = 0;
  for (const track of tl.tracks) {
    if (track.kind !== "video") continue;
    z++;
    if (track.hidden) continue;
    const ext = transitionExtents(track);
    track.clips.forEach((clip, order) => {
      if (!clip.enabled) return;
      const e = ext.get(clip.id);
      out.push({ clip, track, trackZ: z, order, from: clip.start - (e?.pre ?? 0), to: clipEnd(clip) + (e?.post ?? 0), trIn: e?.trIn ?? null, trOut: e?.trOut ?? null });
    });
  }
  return out;
}

/** Fundido cruzado de potencia constante (igual que `xfade_in_gain` en render/plan.rs). */
export const xfadeInGain = (p: number) => Math.sin(Math.min(1, Math.max(0, p)) * (Math.PI / 2));

/** Ganancia de los fundidos de audio de un clip en el fotograma `f`. En un borde con
 *  fundido cruzado, ese manda (el fundido del clip no se suma), como en la exportación. */
export function audioFadeGain(clip: Clip, f: number, xIn: TransitionWindow | null = null, xOut: TransitionWindow | null = null): number {
  const pos = f - clip.start + 0.5;
  let g = 1;
  const fi = clip.audioFadeIn ?? 0;
  const fo = clip.audioFadeOut ?? 0;
  if (xIn) g *= xfadeInGain((f + 0.5 - xIn.start) / xIn.frames);
  else if (fi > 0 && pos < fi) g *= Math.min(1, Math.max(0, pos / fi));
  if (xOut) g *= xfadeInGain(1 - (f + 0.5 - xOut.start) / xOut.frames);
  else if (fo > 0 && pos > clip.duration - fo) g *= Math.min(1, Math.max(0, (clip.duration - pos) / fo));
  return g;
}
