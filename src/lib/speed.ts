// Curvas de velocidad (rampas), igual que crates/astra-core/src/timeline/speed.rs:
// la velocidad relativa va en tramos rectos, con media 1 en [0, 1], y cada clip usa
// una ventana [from, to] de la curva. La velocidad del clip es su velocidad media.

import type { Clip, Frame, Rational, SpeedCurve, SpeedPreset } from "./types";

type Pt = readonly [number, number];

const RAW: Record<SpeedPreset, readonly Pt[]> = {
  montage: [[0, 2.2], [0.2, 2.2], [0.3, 0.6], [0.5, 0.6], [0.6, 2.2], [0.75, 2.2], [0.85, 0.6], [1, 0.6]],
  hero: [[0, 1.8], [0.35, 1.8], [0.45, 0.25], [0.6, 0.25], [0.7, 1.8], [1, 1.8]],
  bullet: [[0, 1.5], [0.4, 0.15], [0.6, 0.15], [1, 1.5]],
  jumpCut: [[0, 1], [0.42, 1], [0.5, 4], [0.58, 1], [1, 1]],
  flashIn: [[0, 4], [0.35, 1], [1, 1]],
  flashOut: [[0, 1], [0.65, 1], [1, 4]],
  slowDown: [[0, 2], [1, 0.4]],
  speedUp: [[0, 0.4], [1, 2]],
};

/** Curvas en el orden en que se ofrecen, con su nombre. */
export const SPEED_PRESETS: { kind: SpeedPreset; label: string; hint: string }[] = [
  { kind: "montage", label: "Montaje", hint: "Dos acelerones con tramos lentos entre medias" },
  { kind: "hero", label: "Héroe", hint: "Rápido, un momento a cámara muy lenta y rápido otra vez" },
  { kind: "bullet", label: "Bala", hint: "Frena hasta casi pararse en el centro" },
  { kind: "jumpCut", label: "Salto", hint: "Un acelerón brusco en el centro" },
  { kind: "flashIn", label: "Entrada rápida", hint: "Entra muy rápido y se calma" },
  { kind: "flashOut", label: "Salida rápida", hint: "Va normal y acaba muy rápido" },
  { kind: "slowDown", label: "Frenar", hint: "Va frenando poco a poco" },
  { kind: "speedUp", label: "Acelerar", hint: "Va acelerando poco a poco" },
];

const cache = new Map<SpeedPreset, Pt[]>();

/** Puntos normalizados: la media de la velocidad en [0, 1] es 1. */
export function presetPoints(p: SpeedPreset): Pt[] {
  let pts = cache.get(p);
  if (!pts) {
    const raw = RAW[p];
    let area = 0;
    for (let i = 1; i < raw.length; i++) area += ((raw[i]![0] - raw[i - 1]![0]) * (raw[i - 1]![1] + raw[i]![1])) / 2;
    pts = raw.map(([u, v]) => [u, v / area] as Pt);
    cache.set(p, pts);
  }
  return pts;
}

/** Velocidad relativa en `u` (constante fuera de [0, 1]). */
export function curveV(p: SpeedPreset, u: number): number {
  const pts = presetPoints(p);
  if (u <= pts[0]![0]) return pts[0]![1];
  for (let i = 1; i < pts.length; i++) {
    const [u0, v0] = pts[i - 1]!;
    const [u1, v1] = pts[i]!;
    if (u <= u1) return u1 > u0 ? v0 + ((v1 - v0) * (u - u0)) / (u1 - u0) : v1;
  }
  return pts[pts.length - 1]![1];
}

/** Integral de la velocidad relativa desde 0 hasta `u` (F(1) = 1). */
export function curveIntegral(p: SpeedPreset, u: number): number {
  const pts = presetPoints(p);
  const first = pts[0]!;
  const last = pts[pts.length - 1]!;
  if (u <= first[0]) return (u - first[0]) * first[1];
  let acc = 0;
  for (let i = 1; i < pts.length; i++) {
    const [u0, v0] = pts[i - 1]!;
    const [u1, v1] = pts[i]!;
    if (u <= u1) {
      const vu = u1 > u0 ? v0 + ((v1 - v0) * (u - u0)) / (u1 - u0) : v1;
      return acc + ((u - u0) * (v0 + vu)) / 2;
    }
    acc += ((u1 - u0) * (v0 + v1)) / 2;
  }
  return acc + (u - last[0]) * last[1];
}

/** Avance relativo (0 al empezar la ventana, 1 al acabar) en la fracción `x` de la duración. */
export function curveProgress(c: SpeedCurve, x: number): number {
  const from = c.from ?? 0;
  const to = c.to ?? 1;
  const span = curveIntegral(c.preset, to) - curveIntegral(c.preset, from);
  if (span <= 0 || to <= from) return x;
  return (curveIntegral(c.preset, from + (to - from) * x) - curveIntegral(c.preset, from)) / span;
}

/** Velocidad instantánea relativa a la media del clip en la fracción `x` de su duración. */
export function curveRelativeSpeed(c: SpeedCurve, x: number): number {
  const from = c.from ?? 0;
  const to = c.to ?? 1;
  const span = curveIntegral(c.preset, to) - curveIntegral(c.preset, from);
  if (span <= 0 || to <= from) return 1;
  return (curveV(c.preset, from + (to - from) * x) * (to - from)) / span;
}

/** Microsegundos de `frames` fotogramas (como `TimeBase::frames_to_us`). */
const framesToUs = (frames: Frame, r: Rational) => Math.round((frames * 1_000_000 * r.den) / r.num);

/** Momento del medio (µs, con decimales) que se ve a `local` fotogramas del inicio del clip. */
export function sourceUsAt(clip: Clip, local: number, r: Rational): number {
  if (clip.freeze) return clip.sourceInUs;
  const c = clip.speedCurve;
  if (c && clip.duration > 0) return clip.sourceInUs + framesToUs(clip.duration, r) * clip.speed * curveProgress(c, local / clip.duration);
  return clip.sourceInUs + ((local * 1_000_000 * r.den) / r.num) * clip.speed;
}

/** Velocidad instantánea a `local` fotogramas del inicio (la media sin curva). */
export function speedAt(clip: Clip, local: number): number {
  const c = clip.speedCurve;
  return c && clip.duration > 0 ? clip.speed * curveRelativeSpeed(c, local / clip.duration) : clip.speed;
}

/** Mayor n ≥ 0 con ok(n) (cierto hasta un punto y falso después). */
function largest(ok: (n: number) => boolean): number {
  if (!ok(0)) return 0;
  let hi = 1;
  while (ok(hi) && hi < 2 ** 40) hi *= 2;
  let lo = Math.floor(hi / 2);
  while (lo + 1 < hi) {
    const mid = Math.floor((lo + hi) / 2);
    if (ok(mid)) lo = mid;
    else hi = mid;
  }
  return ok(hi) ? hi : lo;
}

/** Fotogramas que un clip con curva puede alargarse por el principio. */
export function curveRoomBefore(clip: Clip, r: Rational): Frame {
  return largest((e) => sourceUsAt(clip, -e, r) >= -0.5);
}

/** Fotogramas que un clip con curva puede alargarse por el final sin pasar de `totalUs`. */
export function curveRoomAfter(clip: Clip, totalUs: number, r: Rational): Frame {
  return largest((e) => sourceUsAt(clip, clip.duration + e, r) <= totalUs + 0.5);
}

/** Puntos (x, velocidad relativa a la media) para dibujar la curva de un clip. */
export function curveShape(c: SpeedCurve, samples = 48): [number, number][] {
  return Array.from({ length: samples + 1 }, (_, i) => [i / samples, curveRelativeSpeed(c, i / samples)]);
}

/** Ventana de la curva para la parte del clip entre las fracciones `a` y `b`. */
export function curveWindow(c: SpeedCurve, a: number, b: number): SpeedCurve {
  const from = c.from ?? 0;
  const to = c.to ?? 1;
  return { preset: c.preset, from: from + (to - from) * a, to: from + (to - from) * b };
}

/** Lo que queda de un clip al conservar solo `[a, b)` (fotogramas desde su inicio), como
 *  `Clip::reshape` del núcleo: con curva, el contenido no se mueve. No cambia `start`. */
export function reshapeClip(clip: Clip, a: Frame, b: Frame, r: Rational): Pick<Clip, "sourceInUs" | "duration" | "speed" | "speedCurve"> {
  const base = { sourceInUs: clip.sourceInUs, duration: b - a, speed: clip.speed, speedCurve: clip.speedCurve };
  if (clip.freeze) return base;
  const c = clip.speedCurve;
  if (c && clip.duration > 0) {
    const sa = sourceUsAt(clip, a, r);
    const sb = sourceUsAt(clip, b, r);
    const span = framesToUs(b - a, r);
    return { sourceInUs: Math.round(sa), duration: b - a, speed: span > 0 ? (sb - sa) / span : clip.speed, speedCurve: curveWindow(c, a / clip.duration, b / clip.duration) };
  }
  return { ...base, sourceInUs: clip.sourceInUs + Math.round(((a * r.den) / r.num) * 1e6 * clip.speed) };
}

/** Velocidades relativas mínima y máxima dentro de la ventana (como `SpeedCurve::range`). */
export function curveRange(c: SpeedCurve): [number, number] {
  const from = c.from ?? 0;
  const to = c.to ?? 1;
  const xs = [0, 1];
  for (const [u] of presetPoints(c.preset)) if (u > from && u < to) xs.push((u - from) / (to - from));
  const vs = xs.map((x) => curveRelativeSpeed(c, x));
  return [Math.min(...vs), Math.max(...vs)];
}
