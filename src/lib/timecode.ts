// Código de tiempo SMPTE sin pérdida de fotogramas (HH:MM:SS:FF).
// Se calcula por número de fotograma, nunca acumulando decimales.

import type { Rational } from "./types";

export const fps = (r: Rational): number => r.num / r.den;

/** Fotogramas por segundo redondeados para contar fotogramas en el código (29,97 → 30). */
export const timebase = (r: Rational): number => Math.max(1, Math.round(fps(r)));

/** Fotograma que se está mostrando en el segundo `seconds`. */
export function frameAt(seconds: number, rate: Rational): number {
  if (!Number.isFinite(seconds) || seconds <= 0) return 0;
  // El pequeño margen evita que 1/30 * 30 = 0,99999… caiga en el fotograma anterior.
  return Math.floor(seconds * fps(rate) + 1e-6);
}

/** Segundo que cae en el centro del fotograma `frame` (seguro para buscar en el vídeo). */
export function secondsForFrame(frame: number, rate: Rational): number {
  return (Math.max(0, frame) + 0.5) / fps(rate);
}

export interface TimecodeParts {
  hours: string;
  minutes: string;
  seconds: string;
  frames: string;
  negative: boolean;
}

export function frameToParts(frame: number, rate: Rational): TimecodeParts {
  const base = timebase(rate);
  const negative = frame < 0;
  let f = Math.abs(Math.trunc(frame));
  const frames = f % base;
  f = Math.floor(f / base);
  const seconds = f % 60;
  f = Math.floor(f / 60);
  const minutes = f % 60;
  const hours = Math.floor(f / 60);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  return {
    hours: pad(hours),
    minutes: pad(minutes),
    seconds: pad(seconds),
    frames: pad(frames, String(base - 1).length),
    negative,
  };
}

export function formatTimecode(seconds: number, rate: Rational): string {
  const p = frameToParts(frameAt(seconds, rate), rate);
  return `${p.negative ? "-" : ""}${p.hours}:${p.minutes}:${p.seconds}:${p.frames}`;
}

/** Duración legible: «4:05», «1:02:03», «12 s». */
export function formatDuration(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds)) return "—";
  const total = Math.round(seconds);
  if (total < 60) return `0:${String(total).padStart(2, "0")}`;
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** «29,97», «30», «23,976». */
export function formatFps(r: Rational | null | undefined): string {
  if (!r) return "—";
  const v = fps(r);
  const rounded = Number.isInteger(v) ? String(v) : v.toFixed(3).replace(/0+$/, "");
  return rounded.replace(".", ",");
}
