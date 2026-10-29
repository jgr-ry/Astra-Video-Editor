// Ecualización predefinida del sonido de los clips. Los filtros son los mismos
// que `EqPreset::filters` en crates/astra-core/src/timeline/style.rs: biquads del
// «Audio EQ Cookbook», que Web Audio (vista previa) y FFmpeg (exportación)
// implementan con las mismas fórmulas.

import type { EqPreset, VoiceFx } from "./types";

export interface Biquad {
  kind: "highpass" | "lowpass" | "peaking" | "lowshelf" | "highshelf";
  freq: number;
  q: number;
  gain: number;
}

const Q = Math.SQRT1_2;

export const EQ_PRESETS: Array<{ id: EqPreset; label: string; hint: string; filters: Biquad[] }> = [
  { id: "none", label: "Sin ecualizar", hint: "El sonido tal cual", filters: [] },
  {
    id: "voice",
    label: "Mejorar voz",
    hint: "Quita retumbe y graves sobrantes y realza la presencia de la voz",
    filters: [
      { kind: "highpass", freq: 90, q: Q, gain: 0 },
      { kind: "peaking", freq: 250, q: 1, gain: -2 },
      { kind: "peaking", freq: 3000, q: 1, gain: 4 },
    ],
  },
  { id: "bassBoost", label: "Más graves", hint: "Realza los graves", filters: [{ kind: "lowshelf", freq: 120, q: Q, gain: 6 }] },
  { id: "bassCut", label: "Quitar graves", hint: "Reduce viento, golpes y zumbidos graves", filters: [{ kind: "highpass", freq: 120, q: Q, gain: 0 }] },
  { id: "treble", label: "Más agudos", hint: "Más brillo y claridad", filters: [{ kind: "highshelf", freq: 6000, q: Q, gain: 5 }] },
  {
    id: "radio",
    label: "Radio o teléfono",
    hint: "Sonido de altavoz pequeño",
    filters: [
      { kind: "highpass", freq: 400, q: Q, gain: 0 },
      { kind: "lowpass", freq: 3000, q: Q, gain: 0 },
      { kind: "peaking", freq: 1500, q: 1, gain: 4 },
    ],
  },
];

export const eqFilters = (id: EqPreset | undefined) => EQ_PRESETS.find((p) => p.id === (id ?? "none"))?.filters ?? [];

/**
 * Parámetros de un `BiquadFilterNode` para el filtro. En Web Audio, la Q de los
 * pasa altos y pasa bajos se expresa en dB (resonancia), y los estantes no usan Q
 * (pendiente S = 1, como `width_type=s:width=1` en FFmpeg).
 */
export function biquadParams(f: Biquad): { type: BiquadFilterType; frequency: number; Q: number; gain: number } {
  const isPass = f.kind === "highpass" || f.kind === "lowpass";
  return { type: f.kind, frequency: f.freq, Q: isPass ? 20 * Math.log10(f.q) : f.q, gain: f.gain };
}

// --- Efectos de voz (igual que `VoiceFx` en style.rs) ---

export const VOICE_FX: Array<{ id: VoiceFx; label: string; hint: string }> = [
  { id: "none", label: "Sin efecto", hint: "La voz tal cual" },
  { id: "echo", label: "Eco", hint: "Tres repeticiones que se apagan, como en un valle" },
  { id: "room", label: "Habitación", hint: "Una reverberación corta, como en una habitación" },
  { id: "hall", label: "Sala grande", hint: "Una reverberación larga, como en un auditorio" },
];

/** Ruido pseudoaleatorio en −1…1 (aritmética de 32 bits, igual que `noise_u32`). */
export function noiseU32(k: number): number {
  let x = (Math.imul(k >>> 0, 0x9e3779b1) ^ 0x85ebca6b) >>> 0;
  x = (x ^ (x >>> 16)) >>> 0;
  x = Math.imul(x, 0x7feb352d) >>> 0;
  x = (x ^ (x >>> 15)) >>> 0;
  x = Math.imul(x, 0x846ca68b) >>> 0;
  x = (x ^ (x >>> 16)) >>> 0;
  return (x / 4294967295) * 2 - 1;
}

/** Repeticiones del eco: [retardo en segundos, ganancia]. */
export const echoTaps = (fx: VoiceFx | undefined): Array<[number, number]> =>
  fx === "echo"
    ? [
        [0.28, 0.45],
        [0.56, 0.2],
        [0.84, 0.09],
      ]
    : [];

/** Respuesta al impulso de la reverberación a `sampleRate` (igual que `VoiceFx::reverb_ir`). */
export function reverbIr(fx: VoiceFx | undefined, sampleRate: number): Float32Array<ArrayBuffer> {
  const p = fx === "room" ? [0.012, 0.12, 0.7, 0.3] : fx === "hall" ? [0.03, 0.55, 2.6, 0.4] : null;
  if (!p) return new Float32Array(0);
  const [pre, tau, len, wet] = p as [number, number, number, number];
  const n = Math.round(len * sampleRate);
  const raw = new Float64Array(n);
  let energy = 0;
  for (let i = 0; i < n; i++) {
    const t = i / sampleRate;
    const v = t < pre ? 0 : noiseU32(Math.floor(t * 48000)) * Math.exp(-(t - pre) / tau);
    raw[i] = v;
    energy += v * v;
  }
  const k = energy > 0 ? wet / Math.sqrt(energy) : 0;
  return Float32Array.from(raw, (v) => v * k);
}
