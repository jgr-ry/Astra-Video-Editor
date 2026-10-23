// Opciones y validación de los ajustes de secuencia (mismas reglas que
// ProjectSettings::validate en astra-core, para avisar antes de enviar).

import type { ProjectSettings, Rational } from "./types";

export const FRAME_RATES: Array<{ key: string; label: string; rate: Rational }> = [
  { key: "24000/1001", label: "23,976", rate: { num: 24000, den: 1001 } },
  { key: "24/1", label: "24", rate: { num: 24, den: 1 } },
  { key: "25/1", label: "25", rate: { num: 25, den: 1 } },
  { key: "30000/1001", label: "29,97", rate: { num: 30000, den: 1001 } },
  { key: "30/1", label: "30", rate: { num: 30, den: 1 } },
  { key: "50/1", label: "50", rate: { num: 50, den: 1 } },
  { key: "60000/1001", label: "59,94", rate: { num: 60000, den: 1001 } },
  { key: "60/1", label: "60", rate: { num: 60, den: 1 } },
  { key: "120/1", label: "120", rate: { num: 120, den: 1 } },
];

export const SAMPLE_RATES = [44100, 48000, 96000];

export const rateKey = (r: Rational) => `${r.num}/${r.den}`;

export function validateSettings(s: ProjectSettings): string | null {
  const { width: w, height: h } = s;
  if (!Number.isInteger(w) || !Number.isInteger(h) || w < 16 || h < 16 || w > 16384 || h > 16384) {
    return "La resolución debe estar entre 16 y 16384 píxeles.";
  }
  if (w % 2 !== 0 || h % 2 !== 0) return "El ancho y el alto deben ser números pares.";
  const fps = s.frameRate.num / s.frameRate.den;
  if (!(fps >= 1 && fps <= 240)) return "La frecuencia de fotogramas debe estar entre 1 y 240.";
  return null;
}
