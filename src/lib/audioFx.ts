// Ecualización predefinida del sonido de los clips. Los filtros son los mismos
// que `EqPreset::filters` en crates/astra-core/src/timeline/style.rs: biquads del
// «Audio EQ Cookbook», que Web Audio (vista previa) y FFmpeg (exportación)
// implementan con las mismas fórmulas.

import type { EqPreset } from "./types";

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
