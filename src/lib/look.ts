// Aspecto de los clips en la vista previa. Las fórmulas son las mismas que usa
// la exportación (crates/astra-core/src/timeline/style.rs y render/layer.rs);
// las pruebas de ambos lados comparten valores de referencia.

import type { Animation, AnimKind, BlendMode, ClipEffect, EffectKind, Fill, Reveal, RevealKind, RevealUnit, ChromaKey, ColorAdjust, ColorWheels, Ease, Fit, Key, KeyProp, Keyframes, Look, LookData, Mask, TextSpec, Transform, TransitionKind } from "./types";

export const NEUTRAL_TRANSFORM: Transform = { x: 0, y: 0, scale: 1, rotation: 0, flipH: false, flipV: false };
export const NEUTRAL_COLOR: ColorAdjust = { brightness: 1, contrast: 1, saturation: 1, temperature: 0, tint: 0, hue: 0, sepia: 0, blur: 0, vignette: 0 };
const NO_ANIM: Animation = { kind: "none", frames: 0 };
export const DEFAULT_MASK: Mask = { shape: "none", cx: 0.5, cy: 0.5, width: 0.6, height: 0.6, feather: 0.1, invert: false };

/** Fusiona un parche de aspecto (los objetos anidados se combinan). */
export function mergeLook(base: LookData | undefined, patch: LookData): LookData {
  const out: LookData = { ...base };
  for (const [k, v] of Object.entries(patch) as Array<[keyof LookData, unknown]>) {
    const cur = out[k];
    let merged = v && typeof v === "object" && cur && typeof cur === "object" ? { ...cur, ...v } : v;
    // Las ruedas de color van un nivel más abajo (cada rueda por su lado).
    if (k === "color" && merged && typeof merged === "object") {
      const c = merged as Partial<ColorAdjust>;
      const before = (cur as Partial<ColorAdjust> | undefined)?.wheels;
      const patchW = (v as Partial<ColorAdjust>).wheels;
      if (before && patchW) merged = { ...c, wheels: { ...before, ...patchW } };
    }
    (out as Record<string, unknown>)[k] = merged;
  }
  return out;
}

export const DEFAULT_CHROMA: ChromaKey = { color: "#00ff00", similarity: 0.4, softness: 0.1, spill: 0.5 };

// --- Modos de fusión y clave de color (iguales que en timeline/style.rs) ----------

/** Valor de `mix-blend-mode` de CSS para cada modo. */
export const BLEND_CSS: Record<BlendMode, string> = {
  normal: "normal",
  multiply: "multiply",
  screen: "screen",
  overlay: "overlay",
  darken: "darken",
  lighten: "lighten",
  add: "plus-lighter",
  difference: "difference",
  softLight: "soft-light",
};

export const BLEND_MODES: Array<{ mode: BlendMode; label: string }> = [
  { mode: "normal", label: "Normal" },
  { mode: "multiply", label: "Multiplicar" },
  { mode: "screen", label: "Trama" },
  { mode: "overlay", label: "Superponer" },
  { mode: "softLight", label: "Luz suave" },
  { mode: "darken", label: "Oscurecer" },
  { mode: "lighten", label: "Aclarar" },
  { mode: "add", label: "Sumar (luces)" },
  { mode: "difference", label: "Diferencia" },
];

/** Mezcla de un canal (0–1) de fondo `b` y capa `s` (`BlendMode::blend`). */
export function blendChannel(mode: BlendMode, b: number, s: number): number {
  switch (mode) {
    case "normal":
      return s;
    case "multiply":
      return b * s;
    case "screen":
      return b + s - b * s;
    case "overlay":
      return b <= 0.5 ? 2 * b * s : 2 * b - 1 + s - (2 * b - 1) * s;
    case "darken":
      return Math.min(b, s);
    case "lighten":
      return Math.max(b, s);
    case "add":
      return Math.min(1, b + s);
    case "difference":
      return Math.abs(b - s);
    case "softLight": {
      if (s <= 0.5) return b - (1 - 2 * s) * b * (1 - b);
      const d = b <= 0.25 ? ((16 * b - 12) * b + 4) * b : Math.sqrt(b);
      return b + (2 * s - 1) * (d - b);
    }
  }
}

export function parseHex(c: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(c);
  return m ? [parseInt(m[1]!, 16) / 255, parseInt(m[2]!, 16) / 255, parseInt(m[3]!, 16) / 255] : null;
}

/** Parámetros de la clave (`ChromaKey::params`), o `null` si el color es gris. */
export interface ChromaParams {
  w: [number, number, number];
  u: [number, number, number];
  lo: number;
  soft: number;
  spill: number;
}

export function chromaParams(k: ChromaKey): ChromaParams | null {
  const c = parseHex(k.color);
  if (!c) return null;
  const mean = (c[0] + c[1] + c[2]) / 3;
  const d: [number, number, number] = [c[0] - mean, c[1] - mean, c[2] - mean];
  const norm = d[0] * c[0] + d[1] * c[1] + d[2] * c[2];
  if (norm < 0.01) return null;
  return {
    w: [d[0] / norm, d[1] / norm, d[2] / norm],
    u: d,
    lo: 1 - clamp(k.similarity, 0, 1),
    soft: clamp(k.softness, 0.005, 1),
    spill: clamp(k.spill, 0, 1),
  };
}

/** Aplica la clave a un color (0–1): devuelve el color sin reflejo y la opacidad que deja. */
export function applyChroma(p: ChromaParams, rgb: [number, number, number]): [[number, number, number], number] {
  const score = p.w[0] * rgb[0] + p.w[1] * rgb[1] + p.w[2] * rgb[2];
  const alpha = clamp((p.lo - score) / p.soft, 0, 1);
  const k = p.spill * Math.max(0, score);
  return [[clamp(rgb[0] - k * p.u[0], 0, 1), clamp(rgb[1] - k * p.u[1], 0, 1), clamp(rgb[2] - k * p.u[2], 0, 1)], alpha];
}

// --- Aparición de textos (igual que `reveal_rects` en timeline/style.rs) ---------

/** Progreso (0–1) de la aparición en el fotograma `local`, o `null` si ya se ve entero. */
export function revealProgress(r: Reveal | undefined, local: number): number | null {
  if (!r || r.kind === "none" || r.frames <= 0) return null;
  const p = clamp((local + 0.5) / r.frames, 0, 1);
  return p < 1 ? p : null;
}

/** Rectángulos [x0, y0, x1, y1] visibles: las primeras ⌈p·n⌉ letras, palabras o líneas. */
export function revealRects(units: RevealUnit[], kind: RevealKind, p: number): Array<[number, number, number, number]> {
  const key = (u: RevealUnit, i: number) => (kind === "words" ? u.word : kind === "lines" ? u.line : i);
  const groups = units.reduce((m, u, i) => Math.max(m, key(u, i) + 1), 0);
  const shown = Math.ceil(clamp(p, 0, 1) * groups);
  return units.filter((u, i) => key(u, i) < shown).map((u) => [u.x0, u.y0, u.x1, u.y1]);
}

export const REVEALS: Array<{ kind: RevealKind; label: string }> = [
  { kind: "none", label: "De golpe" },
  { kind: "typewriter", label: "Máquina de escribir" },
  { kind: "words", label: "Palabra a palabra" },
  { kind: "lines", label: "Línea a línea" },
];

// --- Composición: imagen en imagen y pantalla dividida ---------------------------

export interface LayoutPreset {
  id: string;
  label: string;
  patch: LookData;
  /** Zona que ocupa el clip en el cuadro, en fracciones (para la miniatura). */
  box: { left: number; top: number; width: number; height: number };
}

/** Composiciones de un clip que llena el cuadro: en una esquina (imagen en
 *  imagen, con un margen igual en horizontal y en vertical), en una mitad
 *  (pantalla dividida, recortando los lados) o a pantalla completa. */
export function layoutPresets(aspect: number): LayoutPreset[] {
  const s = 0.35;
  const margin = 0.04; // del ancho
  const mx = 0.5 - s / 2 - margin;
  const my = 0.5 - s / 2 - margin * aspect;
  // Las posiciones animadas se quitan: si no, mandarían sobre la nueva.
  const still = { keyframes: { x: [], y: [], scale: [] } };
  const corner = (id: string, label: string, sx: number, sy: number): LayoutPreset => ({
    id,
    label,
    patch: { ...still, transform: { x: sx * mx, y: sy * my, scale: s }, crop: { left: 0, top: 0, right: 0, bottom: 0 } },
    box: { left: 0.5 + sx * mx - s / 2, top: 0.5 + sy * my - s / 2, width: s, height: s },
  });
  const half = (id: string, label: string, side: number): LayoutPreset => ({
    id,
    label,
    patch: { ...still, transform: { x: side * 0.25, y: 0, scale: 1 }, crop: { left: 0.25, top: 0, right: 0.25, bottom: 0 } },
    box: { left: side < 0 ? 0 : 0.5, top: 0, width: 0.5, height: 1 },
  });
  return [
    corner("pip-tr", "Esquina superior derecha", 1, -1),
    corner("pip-tl", "Esquina superior izquierda", -1, -1),
    corner("pip-br", "Esquina inferior derecha", 1, 1),
    corner("pip-bl", "Esquina inferior izquierda", -1, 1),
    half("split-l", "Mitad izquierda", -1),
    half("split-r", "Mitad derecha", 1),
    {
      id: "full",
      label: "Pantalla completa",
      patch: { ...still, transform: { x: 0, y: 0, scale: 1 }, crop: { left: 0, top: 0, right: 0, bottom: 0 } },
      box: { left: 0, top: 0, width: 1, height: 1 },
    },
  ];
}

// --- Fondos (iguales que `Fill::t_at` y `render_fill` en el núcleo) -------------

/** Fondo como `background` de CSS (el navegador usa las mismas fórmulas que el núcleo). */
export function fillCss(f: Fill): string {
  if (f.kind === "linear") return `linear-gradient(${f.angle}deg, ${f.color}, ${f.color2})`;
  if (f.kind === "radial") return `radial-gradient(circle farthest-corner at center, ${f.color}, ${f.color2})`;
  return f.color;
}

/** Posición (0–1) en el degradado del punto (x, y) de un cuadro de w×h. */
export function fillT(f: Fill, x: number, y: number, w: number, h: number): number {
  const cx = x - w / 2;
  const cy = y - h / 2;
  if (f.kind === "linear") {
    const a = (f.angle * Math.PI) / 180;
    const len = Math.abs(w * Math.sin(a)) + Math.abs(h * Math.cos(a));
    return clamp((cx * Math.sin(a) - cy * Math.cos(a)) / Math.max(1e-9, len) + 0.5, 0, 1);
  }
  if (f.kind === "radial") return clamp(Math.hypot(cx, cy) / Math.max(1e-9, Math.hypot(w, h) / 2), 0, 1);
  return 0;
}

export const DEFAULT_FILL: Fill = { kind: "solid", color: "#1e2a44", color2: "#0b0d12", angle: 180 };

export const FILL_PRESETS: Array<{ id: string; label: string; fill: Fill }> = [
  { id: "black", label: "Negro", fill: { ...DEFAULT_FILL, color: "#000000" } },
  { id: "white", label: "Blanco", fill: { ...DEFAULT_FILL, color: "#ffffff" } },
  { id: "night", label: "Azul noche", fill: { ...DEFAULT_FILL, color: "#1e2a44" } },
  { id: "sunset", label: "Atardecer", fill: { kind: "linear", color: "#ff7a59", color2: "#8b3fb8", angle: 160 } },
  { id: "ocean", label: "Océano", fill: { kind: "linear", color: "#2fb6c7", color2: "#1d3a8a", angle: 180 } },
  { id: "mint", label: "Menta", fill: { kind: "linear", color: "#b8f2c9", color2: "#3fbf8f", angle: 135 } },
  { id: "spot", label: "Foco", fill: { kind: "radial", color: "#4a5578", color2: "#0b0d12", angle: 180 } },
  { id: "gold", label: "Dorado", fill: { kind: "radial", color: "#ffe08a", color2: "#b8741a", angle: 180 } },
];

export const KEY_PROPS: KeyProp[] = ["x", "y", "scale", "rotation", "opacity", "volume"];

const noKeys = (): Keyframes => ({ x: [], y: [], scale: [], rotation: [], opacity: [], volume: [] });

/** Aspecto completo a partir de lo que guarda el proyecto (que omite lo neutro). */
export function lookOf(d: LookData | undefined): Look {
  return {
    lut: d?.lut ?? null,
    crop: { left: 0, top: 0, right: 0, bottom: 0, ...d?.crop },
    blend: d?.blend ?? "normal",
    chroma: d?.chroma ? { ...DEFAULT_CHROMA, ...d.chroma } : null,
    keyframes: { ...noKeys(), ...d?.keyframes },
    fit: d?.fit ?? "contain",
    transform: { ...NEUTRAL_TRANSFORM, ...d?.transform },
    opacity: d?.opacity ?? 1,
    fadeIn: d?.fadeIn ?? 0,
    fadeOut: d?.fadeOut ?? 0,
    color: { ...NEUTRAL_COLOR, ...d?.color },
    animIn: { ...NO_ANIM, ...d?.animIn },
    animOut: { ...NO_ANIM, ...d?.animOut },
    mask: { ...DEFAULT_MASK, ...d?.mask },
    effect: d?.effect ? { ...d.effect, intensity: d.effect.intensity ?? 1, speed: d.effect.speed ?? 1 } : null,
  };
}

/** Opacidad de la máscara en el punto (u, v) del clip (igual que `Mask::alpha`). */
export function maskAlpha(m: Mask, u: number, v: number): number {
  const f = Math.min(1, Math.max(0, m.feather));
  const ramp = (d: number) => (d <= 1 - f ? 1 : d >= 1 ? 0 : (1 - d) / f);
  const hw = Math.max(1e-6, m.width / 2);
  const hh = Math.max(1e-6, m.height / 2);
  let a = 1;
  if (m.shape === "ellipse") a = ramp(Math.hypot((u - m.cx) / hw, (v - m.cy) / hh));
  else if (m.shape === "rectangle") a = ramp(Math.abs((u - m.cx) / hw)) * ramp(Math.abs((v - m.cy) / hh));
  return m.invert && m.shape !== "none" ? 1 - a : a;
}

const maskCache = new Map<string, string>();

/** Imagen (data URL) de la máscara para `mask-image`, calculada con `maskAlpha`. */
export function maskImage(m: Mask, aspect: number): string | null {
  if (m.shape === "none" || typeof document === "undefined") return null;
  const w = 256;
  const h = Math.max(8, Math.min(1024, Math.round(w / Math.max(0.05, aspect))));
  const key = `${JSON.stringify(m)}|${w}x${h}`;
  const hit = maskCache.get(key);
  if (hit) return hit;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  const img = ctx.createImageData(w, h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      img.data[i] = img.data[i + 1] = img.data[i + 2] = 255;
      img.data[i + 3] = Math.round(maskAlpha(m, (x + 0.5) / w, (y + 0.5) / h) * 255);
    }
  }
  ctx.putImageData(img, 0, 0);
  const url = canvas.toDataURL("image/png");
  if (maskCache.size > 64) maskCache.clear();
  maskCache.set(key, url);
  return url;
}

export const NEUTRAL_WHEELS: ColorWheels = { lift: [0, 0, 0], gamma: [1, 1, 1], gain: [1, 1, 1] };

/** Ruedas de color de un ajuste (neutras si no hay). */
export const wheelsOf = (c: Partial<ColorAdjust>): ColorWheels => ({ ...NEUTRAL_WHEELS, ...c.wheels });

export function wheelsNeutral(w: Partial<ColorWheels> | undefined): boolean {
  const full = { ...NEUTRAL_WHEELS, ...w };
  return (["lift", "gamma", "gain"] as const).every((k) => full[k].every((v, i) => v === NEUTRAL_WHEELS[k][i]));
}

/** Pendiente, ordenada y exponente de un canal (igual que `ColorWheels::transfer`). */
export function wheelTransfer(w: ColorWheels, c: 0 | 1 | 2): [number, number, number] {
  const lift = clamp(w.lift[c], -1, 1);
  const gain = clamp(w.gain[c], 0, 4);
  const gamma = clamp(w.gamma[c], 0.2, 5);
  return [gain * (1 - lift), gain * lift, 1 / gamma];
}

/** Salida (0–1) de un canal para una entrada en 0–1 (igual que `ColorWheels::apply`). */
export function wheelApply(w: ColorWheels, c: 0 | 1 | 2, v: number): number {
  const [slope, intercept, exponent] = wheelTransfer(w, c);
  return clamp(slope * v + intercept, 0, 1) ** exponent;
}

export function hasColor(c: ColorAdjust): boolean {
  return (["brightness", "contrast", "saturation", "temperature", "tint", "hue", "sepia"] as const).some((k) => c[k] !== NEUTRAL_COLOR[k]);
}

/** Matriz 4×5 por filas, como `feColorMatrix`. */
export type ColorMatrix = number[][];

function mul(b: ColorMatrix, a: ColorMatrix): ColorMatrix {
  const out: ColorMatrix = [0, 1, 2, 3].map(() => [0, 0, 0, 0, 0]);
  for (let i = 0; i < 4; i++) {
    for (let j = 0; j < 5; j++) {
      let v = 0;
      for (let k = 0; k < 4; k++) v += b[i]![k]! * a[k]![j]!;
      if (j === 4) v += b[i]![4]!;
      out[i]![j] = v;
    }
  }
  return out;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Balance de blancos → luminosidad → contraste → saturación → tono → sepia. */
export function colorMatrix(c: ColorAdjust): ColorMatrix {
  const t = clamp(c.temperature, -1, 1);
  const g = clamp(c.tint, -1, 1);
  const wb = [
    [1 + 0.2 * t, 0, 0, 0, 0],
    [0, 1 - 0.2 * g, 0, 0, 0],
    [0, 0, 1 - 0.2 * t, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  const b = Math.max(0, c.brightness);
  const bright = [
    [b, 0, 0, 0, 0],
    [0, b, 0, 0, 0],
    [0, 0, b, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  const k = Math.max(0, c.contrast);
  const o = 0.5 * (1 - k);
  const contrast = [
    [k, 0, 0, 0, o],
    [0, k, 0, 0, o],
    [0, 0, k, 0, o],
    [0, 0, 0, 1, 0],
  ];
  const s = Math.max(0, c.saturation);
  const sat = [
    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0, 0],
    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0, 0],
    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  const rad = (c.hue * Math.PI) / 180;
  const [sin, cos] = [Math.sin(rad), Math.cos(rad)];
  const hue = [
    [0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928, 0, 0],
    [0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.14, 0.072 - cos * 0.072 - sin * 0.283, 0, 0],
    [0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  const a = 1 - clamp(c.sepia, 0, 1);
  const sepia = [
    [0.393 + 0.607 * a, 0.769 - 0.769 * a, 0.189 - 0.189 * a, 0, 0],
    [0.349 - 0.349 * a, 0.686 + 0.314 * a, 0.168 - 0.168 * a, 0, 0],
    [0.272 - 0.272 * a, 0.534 - 0.534 * a, 0.131 + 0.869 * a, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  let m: ColorMatrix = [
    [1, 0, 0, 0, 0],
    [0, 1, 0, 0, 0],
    [0, 0, 1, 0, 0],
    [0, 0, 0, 1, 0],
  ];
  for (const step of [wb, bright, contrast, sat, hue, sepia]) m = mul(step, m);
  return m;
}

/** Valores para el atributo `values` de `feColorMatrix`. */
export const matrixValues = (m: ColorMatrix): string => m.flat().map((v) => +v.toFixed(5)).join(" ");

/** Encuadre de un medio en el cuadro, en las mismas unidades que `canvas`. */
export function fitSize(src: [number, number], canvas: [number, number], fit: Fit): [number, number] {
  const [sw, sh] = [Math.max(1, src[0]), Math.max(1, src[1])];
  const [cw, ch] = canvas;
  if (fit === "stretch") return [cw, ch];
  const s = fit === "cover" ? Math.max(cw / sw, ch / sh) : Math.min(cw / sw, ch / sh);
  return [sw * s, sh * s];
}

const easeOut = (t: number) => 1 - Math.pow(1 - clamp(t, 0, 1), 3);

// --- Fotogramas clave (iguales que `eval_keys` en timeline/style.rs) -------------

const easeInOutKey = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);

/** Valor de una lista ordenada de fotogramas clave en el fotograma `f` (o `null` si no hay). */
export function evalKeys(keys: Key[] | undefined, f: number): number | null {
  if (!keys?.length) return null;
  const first = keys[0]!;
  const last = keys[keys.length - 1]!;
  if (f <= first.frame) return first.value;
  if (f >= last.frame) return last.value;
  let i = 0;
  while (i + 1 < keys.length && keys[i + 1]!.frame <= f) i++;
  const a = keys[i]!;
  const b = keys[Math.min(i + 1, keys.length - 1)]!;
  const span = b.frame - a.frame;
  if (span <= 0) return b.value;
  const t0 = (f - a.frame) / span;
  const ease: Ease = a.ease ?? "smooth";
  const t = ease === "linear" ? t0 : ease === "hold" ? 0 : easeInOutKey(t0);
  return a.value + (b.value - a.value) * t;
}

/** Transformación en el fotograma `local` del clip, con sus fotogramas clave. */
export function transformAt(look: Look, local: number): Transform {
  const k = look.keyframes;
  const t = look.transform;
  return {
    ...t,
    x: evalKeys(k.x, local) ?? t.x,
    y: evalKeys(k.y, local) ?? t.y,
    scale: evalKeys(k.scale, local) ?? t.scale,
    rotation: evalKeys(k.rotation, local) ?? t.rotation,
  };
}

/** Opacidad en el fotograma `local` (sin fundidos ni animaciones). */
export const opacityAt = (look: Look, local: number) => evalKeys(look.keyframes.opacity, local) ?? look.opacity;

/** Inserta o sustituye el fotograma clave de `frame` (conserva su suavizado si ya existía). */
export function upsertKey(keys: Key[], frame: number, value: number, ease?: Ease): Key[] {
  const out = keys.filter((k) => k.frame !== frame);
  const prev = keys.find((k) => k.frame === frame);
  const e = ease ?? prev?.ease;
  out.push(e && e !== "smooth" ? { frame, value, ease: e } : { frame, value });
  return out.sort((a, b) => a.frame - b.frame);
}

export const keyAt = (keys: Key[], frame: number) => keys.find((k) => k.frame === frame) ?? null;

/** Valor fijo (sin animar) de una propiedad. */
export function staticValue(look: Look, prop: KeyProp, volume = 1): number {
  if (prop === "opacity") return look.opacity;
  if (prop === "volume") return volume;
  return look.transform[prop];
}

/** Parche que fija el valor estático de una propiedad (no vale para el volumen). */
export function staticPatch(prop: Exclude<KeyProp, "volume">, value: number): LookData {
  return prop === "opacity" ? { opacity: value } : { transform: { [prop]: value } };
}



export interface AnimatedState {
  opacity: number;
  dx: number;
  dy: number;
  scale: number;
  /** Giro añadido (grados), desenfoque (fracción de la altura), desenfoque de movimiento,
   *  estirado y separación de colores (igual que `AnimatedState` en el núcleo). */
  rotation: number;
  blur: number;
  motionBlur: [number, number];
  stretch: [number, number];
  rgbSplit: number;
}

/** Caída con botes al llegar (igual que `ease_out_bounce`). */
const easeOutBounce = (x: number) => {
  const t = clamp(x, 0, 1);
  const n1 = 7.5625;
  const d1 = 2.75;
  if (t < 1 / d1) return n1 * t * t;
  if (t < 2 / d1) return n1 * (t - 1.5 / d1) ** 2 + 0.75;
  if (t < 2.5 / d1) return n1 * (t - 2.25 / d1) ** 2 + 0.9375;
  return n1 * (t - 2.625 / d1) ** 2 + 0.984375;
};

/** Fundidos y animaciones de un clip en el fotograma `local` (0 = primero). */
export function animate(local: number, duration: number, look: Look): AnimatedState {
  const st: AnimatedState = { opacity: 1, dx: 0, dy: 0, scale: 1, rotation: 0, blur: 0, motionBlur: [0, 0], stretch: [1, 1], rgbSplit: 0 };
  const pos = local + 0.5;
  if (look.fadeIn > 0 && pos < look.fadeIn) st.opacity *= clamp(pos / look.fadeIn, 0, 1);
  if (look.fadeOut > 0 && pos > duration - look.fadeOut) st.opacity *= clamp((duration - pos) / look.fadeOut, 0, 1);
  const apply = (kind: AnimKind, p: number) => {
    const e = easeOut(p);
    switch (kind) {
      case "fade":
        st.opacity *= e;
        break;
      case "slideLeft":
        st.dx -= 1 - e;
        break;
      case "slideRight":
        st.dx += 1 - e;
        break;
      case "slideUp":
        st.dy -= 1 - e;
        break;
      case "slideDown":
        st.dy += 1 - e;
        break;
      case "zoom":
        st.scale *= 0.6 + 0.4 * e;
        st.opacity *= e;
        break;
      case "rotate":
        st.rotation -= 180 * (1 - e);
        st.scale *= 0.5 + 0.5 * e;
        st.opacity *= e;
        break;
      case "bounce":
        st.scale *= 0.3 + 0.7 * easeOutBack(p);
        st.opacity *= Math.min(1, 3 * p);
        break;
      case "blurIn":
        st.blur = Math.hypot(st.blur, 0.04 * (1 - e));
        st.opacity *= e;
        break;
      case "swing":
        st.rotation += 20 * (1 - p) ** 2 * Math.cos(3 * Math.PI * p);
        st.opacity *= Math.min(1, 3 * p);
        break;
      case "drop":
        st.dy -= 1 - easeOutBounce(p);
        break;
      case "swipeIn":
        st.dx -= 1 - e;
        st.motionBlur[0] = Math.hypot(st.motionBlur[0], 0.08 * (1 - e));
        break;
      case "stretchIn":
        st.stretch[0] *= 1 + 1.5 * (1 - e);
        st.opacity *= e;
        break;
      case "flip":
        st.stretch[0] *= Math.sin((Math.PI / 2) * clamp(p, 0, 1));
        st.opacity *= Math.min(1, 4 * p);
        break;
      case "spiral":
        st.rotation -= 360 * (1 - e);
        st.scale *= Math.max(e, 0.01);
        st.opacity *= e;
        break;
      case "shake": {
        const q = clamp(1 - p, 0, 1);
        st.dx += 0.04 * q * jitter(p, 1);
        st.dy += 0.03 * q * jitter(p, 3.7);
        st.opacity *= Math.min(1, 3 * p);
        break;
      }
      case "glitch": {
        const q = clamp(1 - p, 0, 1);
        st.dx += 0.03 * q * jitter(p, 0);
        st.rgbSplit += 0.03 * q;
        st.opacity *= Math.min(1, 4 * p);
        break;
      }
      default:
        break;
    }
  };
  const { animIn, animOut } = look;
  if (animIn.kind !== "none" && animIn.frames > 0 && pos < animIn.frames) apply(animIn.kind, pos / animIn.frames);
  if (animOut.kind !== "none" && animOut.frames > 0 && pos > duration - animOut.frames) apply(animOut.kind, (duration - pos) / animOut.frames);
  if (animIn.kind === "kenBurns" || animOut.kind === "kenBurns") st.scale *= 1 + 0.12 * clamp(pos / Math.max(1, duration), 0, 1);
  return st;
}

/** Polígono en fracciones del cuadro. */
export type Polygon = Array<[number, number]>;

export interface TransitionFrame {
  outOpacity: number;
  inOpacity: number;
  outOffset: [number, number];
  inOffset: [number, number];
  outScale: number;
  inScale: number;
  /** Giro añadido, en grados. */
  outRotation: number;
  inRotation: number;
  /** Desenfoque añadido, en fracción de la altura del cuadro. */
  outBlur: number;
  inBlur: number;
  inRect: [number, number, number, number];
  inIris: number | null;
  /** Unión de polígonos visibles del entrante (`[]` = nada). */
  inPolys: Polygon[] | null;
  /** Borde suave del entrante (cortinillas e iris difuminados). */
  inSoft: SoftEdge | null;
  /** Fundido sobre el saliente: [color 0–1, opacidad]. */
  dip: [number, number] | null;
  /** Destello sobre el entrante: [color 0–1, opacidad]. */
  flash: [number, number] | null;
  /** Escala añadida en horizontal y en vertical (estirar, aplastar, voltear). */
  outStretch: [number, number];
  inStretch: [number, number];
  /** Desenfoque de movimiento en horizontal y en vertical (fracción de la altura). */
  outMotionBlur: [number, number];
  inMotionBlur: [number, number];
  /** Separación de colores (rojo a la izquierda, azul a la derecha), en fracción del ancho. */
  outRgbSplit: number;
  inRgbSplit: number;
  /** Luces sumadas encima (fusión «trama»), sobre el entrante. */
  glows: Glow[];
}

/** Mancha de luz redonda (igual que `Glow` en timeline/style.rs). */
export interface Glow {
  /** Color (0–1). */
  color: [number, number, number];
  alpha: number;
  /** Centro en fracciones del cuadro y radio en fracción de su altura. */
  cx: number;
  cy: number;
  radius: number;
}

/** Fondo CSS de una luz en un cuadro de `fw`×`fh` px (degradado lineal del color a transparente). */
export function glowCss(g: Glow, fw: number, fh: number): string {
  const [r, gg, b] = g.color.map((c) => Math.round(c * 255));
  return `radial-gradient(circle ${g.radius * fh}px at ${g.cx * fw}px ${g.cy * fh}px, rgba(${r}, ${gg}, ${b}, ${g.alpha}) 0, rgba(${r}, ${gg}, ${b}, 0) ${g.radius * fh}px)`;
}

/** Algún lado necesita procesar la imagen (desenfoques o separación de colores). */
export const processesImage = (t: TransitionFrame) =>
  t.outBlur > 0 || t.inBlur > 0 || t.outMotionBlur.some((v) => v !== 0) || t.inMotionBlur.some((v) => v !== 0) || t.outRgbSplit !== 0 || t.inRgbSplit !== 0;

/** Rebote al llegar (igual que `ease_out_back`). */
const easeOutBack = (t: number) => {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const c1 = 1.70158;
  const c3 = c1 + 1;
  return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
};

/** Temblor determinista (igual que `jitter`). */
const jitter = (p: number, seed: number) => clamp(Math.sin(p * 97 + seed) * Math.cos(p * 41 + seed * 1.7), -1, 1);

/** Número de barras de la transición «Barras». */
export const BARS = 6;

const easeInOut = (t: number) => {
  const x = clamp(t, 0, 1);
  return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
};

const smoothstep = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};

/** Número de bandas de las persianas (igual que `BLINDS` en Rust). */
export const BLINDS = 8;

/** Fotograma de una transición (`render/style.rs::transition_frame`). `aspect` = ancho / alto. */
/** Borde suave (igual que `SoftEdge` en el núcleo): recto con el ángulo de CSS o circular. */
export type SoftEdge = { kind: "linear"; angle: number; from: number; to: number } | { kind: "radial"; from: number; to: number };

/** Anchura del borde de las transiciones suaves (fracción del recorrido). */
export const SOFT_WIDTH = 0.3;

/** Opacidad del borde suave en el punto (x, y) de un cuadro de `w`×`h` (como `SoftEdge::alpha`). */
export function softAlpha(s: SoftEdge, x: number, y: number, w: number, h: number): number {
  const ramp = (t: number) => (t <= s.from ? 1 : t >= s.to ? 0 : (s.to - t) / (s.to - s.from));
  if (s.kind === "radial") return ramp(Math.hypot(x - w / 2, y - h / 2) / Math.max(1e-9, Math.hypot(w, h) / 2));
  const r = (s.angle * Math.PI) / 180;
  const len = Math.abs(w * Math.sin(r)) + Math.abs(h * Math.cos(r));
  return ramp(((x - w / 2) * Math.sin(r) - (y - h / 2) * Math.cos(r)) / Math.max(1e-9, len) + 0.5);
}

/** Máscara CSS equivalente (degradado de opaco a transparente). */
export function softMaskCss(s: SoftEdge): string {
  const stops = `#000 ${s.from * 100}%, transparent ${s.to * 100}%`;
  return s.kind === "radial" ? `radial-gradient(circle farthest-corner at 50% 50%, ${stops})` : `linear-gradient(${s.angle}deg, ${stops})`;
}

/** Contorno de una forma en unidades de alto, centrado (y hacia abajo), y su radio
 *  mínimo; igual que `shape_outline` del núcleo. */
export function shapeOutline(kind: "star" | "heart" | "hexagon" | "cross"): [Polygon, number] {
  const PI = Math.PI;
  switch (kind) {
    case "star": {
      const inner = 0.45;
      const pts: Polygon = Array.from({ length: 10 }, (_, i) => {
        const a = -PI / 2 + (PI * i) / 5;
        const r = i % 2 === 0 ? 1 : inner;
        return [Math.cos(a) * r, Math.sin(a) * r];
      });
      return [pts, inner];
    }
    case "heart": {
      const n = 48;
      const pts: Polygon = Array.from({ length: n }, (_, i) => {
        const t = (2 * PI * i) / n;
        const x = (16 * Math.sin(t) ** 3) / 17;
        const y = -(13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t)) / 17;
        return [x, y - 0.2];
      });
      return [pts, 0.49];
    }
    case "hexagon":
      return [Array.from({ length: 6 }, (_, i) => [Math.cos((PI * i) / 3), Math.sin((PI * i) / 3)] as [number, number]), Math.cos(PI / 6)];
    default: {
      const w = 0.19;
      return [[[w, -1], [w, -w], [1, -w], [1, w], [w, w], [w, 1], [-w, 1], [-w, w], [-1, w], [-1, -w], [-w, -w], [-w, -1]], 0.2687];
    }
  }
}

export function transitionFrame(kind: TransitionKind, progress: number, aspect = 16 / 9): TransitionFrame {
  const p = clamp(progress, 0, 1);
  const f: TransitionFrame = {
    outOpacity: 1,
    inOpacity: 1,
    outOffset: [0, 0],
    inOffset: [0, 0],
    outScale: 1,
    inScale: 1,
    outRotation: 0,
    inRotation: 0,
    outBlur: 0,
    inBlur: 0,
    inRect: [0, 0, 1, 1],
    inIris: null,
    inPolys: null,
    inSoft: null,
    dip: null,
    flash: null,
    outStretch: [1, 1],
    inStretch: [1, 1],
    outMotionBlur: [0, 0],
    inMotionBlur: [0, 0],
    outRgbSplit: 0,
    inRgbSplit: 0,
    glows: [],
  };
  const e = easeOut(p);
  const io = easeInOut(p);
  const env = 1 - Math.abs(2 * p - 1);
  const cut = p >= 0.5 ? 1 : 0;
  switch (kind) {
    case "dissolve":
      f.inOpacity = p;
      break;
    case "dipToBlack":
    case "dipToWhite": {
      const c = kind === "dipToWhite" ? 1 : 0;
      if (p < 0.5) {
        f.inOpacity = 0;
        f.dip = [c, p * 2];
      } else {
        f.outOpacity = 0;
        f.dip = [c, 1];
        f.inOpacity = (p - 0.5) * 2;
      }
      break;
    }
    case "wipeRight":
      f.inRect = [0, 0, p, 1];
      break;
    case "wipeLeft":
      f.inRect = [1 - p, 0, 1, 1];
      break;
    case "wipeDown":
      f.inRect = [0, 0, 1, p];
      break;
    case "wipeUp":
      f.inRect = [0, 1 - p, 1, 1];
      break;
    case "pushLeft":
      f.outOffset = [-e, 0];
      f.inOffset = [1 - e, 0];
      break;
    case "pushRight":
      f.outOffset = [e, 0];
      f.inOffset = [e - 1, 0];
      break;
    case "pushUp":
      f.outOffset = [0, -e];
      f.inOffset = [0, 1 - e];
      break;
    case "pushDown":
      f.outOffset = [0, e];
      f.inOffset = [0, e - 1];
      break;
    case "slideLeft":
      f.inOffset = [1 - e, 0];
      break;
    case "slideRight":
      f.inOffset = [e - 1, 0];
      break;
    case "slideUp":
      f.inOffset = [0, 1 - e];
      break;
    case "slideDown":
      f.inOffset = [0, e - 1];
      break;
    case "zoomIn":
      f.inScale = 0.3 + 0.7 * e;
      f.inOpacity = e;
      break;
    case "zoomOut":
      f.inScale = 1.6 - 0.6 * e;
      f.inOpacity = e;
      break;
    case "iris":
      f.inIris = p;
      break;
    case "blurDissolve":
      f.inOpacity = p;
      f.outBlur = 0.025 * p;
      f.inBlur = 0.025 * (1 - p);
      break;
    case "crossZoom":
      f.outScale = 1 + io;
      f.outBlur = 0.03 * io;
      f.inScale = 2 - io;
      f.inBlur = 0.03 * (1 - io);
      f.inOpacity = smoothstep(0.35, 0.65, p);
      break;
    case "spin":
      f.inScale = 0.05 + 0.95 * e;
      f.inRotation = -270 * (1 - e);
      f.inOpacity = Math.min(1, p * 3);
      break;
    case "whipLeft":
    case "whipRight": {
      const d = kind === "whipLeft" ? 1 : -1;
      const blur = 0.16 * p * (1 - p);
      f.outOffset = [-d * io, 0];
      f.inOffset = [d * (1 - io), 0];
      f.outBlur = blur;
      f.inBlur = blur;
      break;
    }
    case "blindsH":
    case "blindsV": {
      f.inPolys = Array.from({ length: BLINDS }, (_, i) => {
        const a = i / BLINDS;
        const b = a + p / BLINDS;
        return kind === "blindsH"
          ? ([[0, a], [1, a], [1, b], [0, b]] as Polygon)
          : ([[a, 0], [b, 0], [b, 1], [a, 1]] as Polygon);
      });
      break;
    }
    case "clockWipe": {
      if (p < 1) {
        const asp = Math.max(0.01, aspect);
        const r = Math.sqrt(asp * asp + 1);
        const sweep = 2 * Math.PI * p;
        const steps = Math.max(1, Math.ceil(sweep / (Math.PI / 30)));
        const poly: Polygon = [[0.5, 0.5]];
        for (let i = 0; i <= steps; i++) {
          const a = -Math.PI / 2 + (sweep * i) / steps;
          poly.push([0.5 + (Math.cos(a) * r) / asp, 0.5 + Math.sin(a) * r]);
        }
        f.inPolys = p > 0 ? [poly] : [];
      }
      break;
    }
    case "diamond":
      f.inPolys = [[[0.5, 0.5 - p], [0.5 + p, 0.5], [0.5, 0.5 + p], [0.5 - p, 0.5]]];
      break;
    case "doorsOpenH":
      f.inRect = [0.5 - p / 2, 0, 0.5 + p / 2, 1];
      break;
    case "doorsOpenV":
      f.inRect = [0, 0.5 - p / 2, 1, 0.5 + p / 2];
      break;
    case "boxIn":
      f.inRect = [0.5 - p / 2, 0.5 - p / 2, 0.5 + p / 2, 0.5 + p / 2];
      break;
    case "wipeDiagonal":
      f.inPolys = [[[0, 0], [2 * p, 0], [0, 2 * p]]];
      break;
    case "flash":
      f.inOpacity = smoothstep(0.45, 0.55, p);
      f.flash = [1, Math.max(0, 1 - Math.abs(2 * p - 1))];
      break;
    case "swipeLeft":
    case "swipeRight":
    case "swipeUp":
    case "swipeDown": {
      const mb = 0.1 * 4 * p * (1 - p);
      const [dir, blur]: [[number, number], [number, number]] =
        kind === "swipeLeft" ? [[-1, 0], [mb, 0]] : kind === "swipeRight" ? [[1, 0], [mb, 0]] : kind === "swipeUp" ? [[0, -1], [0, mb]] : [[0, 1], [0, mb]];
      f.outOffset = [dir[0] * io + 0, dir[1] * io + 0];
      f.inOffset = [-dir[0] * (1 - io) + 0, -dir[1] * (1 - io) + 0];
      f.outMotionBlur = blur;
      f.inMotionBlur = [...blur];
      break;
    }
    case "glitch": {
      const off: [number, number] = [0.04 * env * jitter(p, 0), 0.015 * env * jitter(p, 2.3)];
      const stretch: [number, number] = [1 + 0.06 * env * jitter(p, 5.1), 1];
      f.outOffset = off;
      f.inOffset = [...off];
      f.outStretch = stretch;
      f.inStretch = [...stretch];
      f.outRgbSplit = 0.025 * env;
      f.inRgbSplit = 0.025 * env;
      f.outOpacity = 1 - cut;
      f.inOpacity = cut;
      break;
    }
    case "rgbSplit":
      f.inOpacity = smoothstep(0.3, 0.7, p);
      f.outRgbSplit = 0.03 * env;
      f.inRgbSplit = 0.03 * env;
      f.outScale = 1 + 0.06 * env;
      f.inScale = 1 + 0.06 * env;
      break;
    case "shake": {
      const off: [number, number] = [0.05 * env * jitter(p, 1), 0.035 * env * jitter(p, 3.7)];
      const rot = 3 * env * jitter(p, 7.9);
      f.outOffset = off;
      f.inOffset = [...off];
      f.outRotation = rot;
      f.inRotation = rot;
      f.outScale = 1 + 0.08 * env;
      f.inScale = 1 + 0.08 * env;
      f.outBlur = 0.006 * env;
      f.inBlur = 0.006 * env;
      f.inOpacity = smoothstep(0.45, 0.55, p);
      break;
    }
    case "lightLeak": {
      const a = 4 * p * (1 - p);
      f.inOpacity = smoothstep(0.25, 0.75, p);
      f.glows = [
        { color: [1, 0.55, 0.2], alpha: 0.9 * a, cx: -0.2 + 1.4 * p, cy: 0.3, radius: 0.9 },
        { color: [1, 0.85, 0.45], alpha: 0.8 * a, cx: 1.2 - 1.2 * p, cy: 0.75, radius: 0.7 },
      ];
      break;
    }
    case "filmBurn":
      f.inOpacity = smoothstep(0.45, 0.55, p);
      f.glows = [
        { color: [1, 0.45, 0.1], alpha: Math.min(1, 2 * env), cx: 0.1, cy: 0.9, radius: 0.3 + 1.8 * env },
        { color: [1, 0.95, 0.8], alpha: env * env, cx: 0.1, cy: 0.9, radius: 0.2 + 1.2 * env },
      ];
      break;
    case "bounceUp":
      f.inOffset = [0, 1 - easeOutBack(p)];
      break;
    case "bounceLeft":
      f.inOffset = [1 - easeOutBack(p), 0];
      break;
    case "stretch":
      f.outStretch = [1 + 2 * io, 1];
      f.outOpacity = 1 - smoothstep(0.3, 0.6, p);
      f.inStretch = [3 - 2 * io, 1];
      f.inOpacity = smoothstep(0.35, 0.7, p);
      f.outMotionBlur = [0.04 * env, 0];
      f.inMotionBlur = [0.04 * env, 0];
      break;
    case "flipH":
    case "flipV": {
      const c = Math.abs(Math.cos(Math.PI * p));
      const squash: [number, number] = kind === "flipH" ? [c, 1] : [1, c];
      f.outStretch = squash;
      f.inStretch = [...squash];
      f.outScale = 1 - 0.15 * env;
      f.inScale = 1 - 0.15 * env;
      f.outOpacity = 1 - cut;
      f.inOpacity = cut;
      break;
    }
    case "zoomSpin":
      f.outScale = 1 + 0.8 * io;
      f.outRotation = 120 * io;
      f.outBlur = 0.02 * env;
      f.outOpacity = 1 - smoothstep(0.4, 0.6, p);
      f.inScale = 1.8 - 0.8 * io;
      f.inRotation = -120 * (1 - io) + 0;
      f.inBlur = 0.02 * env;
      f.inOpacity = smoothstep(0.4, 0.6, p);
      break;
    case "bars": {
      const polys: Polygon[] = [];
      for (let i = 0; i < BARS; i++) {
        const t = easeInOut((p - i * 0.06) / 0.7);
        if (t <= 0) continue;
        const [x0, x1] = [i / BARS, (i + 1) / BARS];
        const [y0, y1] = i % 2 === 0 ? [0, t] : [1 - t, 1];
        polys.push([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
      }
      f.inPolys = polys;
      break;
    }
    case "punchZoom":
      f.outScale = 1 + 0.25 * smoothstep(0, 0.5, p);
      f.inScale = 1.25 - 0.25 * Math.max(0, easeOut((p - 0.5) * 2)) * cut;
      f.outBlur = 0.012 * env;
      f.inBlur = 0.012 * env;
      f.outOpacity = 1 - cut;
      f.inOpacity = cut;
      break;
    case "softWipeRight":
    case "softWipeLeft":
    case "softWipeUp":
    case "softWipeDown":
    case "softWipeDiagonal":
    case "softIris":
      if (p < 1) {
        // El centro del borde va de −w/2 a 1 + w/2: al empezar no se ve nada y al acabar lo cubre todo.
        const w = SOFT_WIDTH;
        const e = -w / 2 + io * (1 + w);
        const [from, to] = [e - w / 2, e + w / 2];
        const angle = ({ softWipeRight: 90, softWipeLeft: 270, softWipeUp: 0, softWipeDown: 180, softWipeDiagonal: 135, softIris: 0 } as const)[kind];
        f.inSoft = kind === "softIris" ? { kind: "radial", from, to } : { kind: "linear", angle, from, to };
      }
      break;
    case "star":
    case "heart":
    case "hexagon":
    case "cross":
      if (p < 1) {
        const [outline, minR] = shapeOutline(kind);
        const a = Math.max(0.01, aspect);
        // Al final, el borde más cercano pasa por las esquinas del cuadro.
        const cover = (Math.sqrt(a * a + 1) / 2 / minR) * 1.02;
        const scale = cover * io;
        // La estrella y el hexágono giran un poco mientras crecen.
        const turn = ({ star: -72, hexagon: 60, cross: 45, heart: 0 } as const)[kind] * (1 - io);
        const s = Math.sin((turn * Math.PI) / 180);
        const c = Math.cos((turn * Math.PI) / 180);
        const poly: Polygon = outline.map(([x, y]) => [0.5 + ((x * c - y * s) * scale) / a, 0.5 + (x * s + y * c) * scale]);
        f.inPolys = p > 0 ? [poly] : [];
      }
      break;
  }
  return f;
}

/** Trazado SVG (`d`) de una unión de polígonos en fracciones (para `clipPathUnits="objectBoundingBox"`). */
export function polygonsPath(polys: Polygon[]): string {
  if (!polys.length) return "M0 0Z";
  return polys.map((poly) => `M${poly.map(([x, y]) => `${+x.toFixed(5)} ${+y.toFixed(5)}`).join("L")}Z`).join("");
}

/** `true` si el punto está dentro de alguno de los polígonos (regla par-impar). */
export function insidePolygons(polys: Polygon[], x: number, y: number): boolean {
  return polys.some((poly) => {
    let inside = false;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
      const [xi, yi] = poly[i]!;
      const [xj, yj] = poly[j]!;
      if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    return poly.length >= 3 && inside;
  });
}

// --- Catálogos para la interfaz ---------------------------------------------------

export const TRANSITIONS: Array<{ kind: TransitionKind; label: string; group: string }> = [
  { kind: "dissolve", label: "Fundido encadenado", group: "Fundidos" },
  { kind: "dipToBlack", label: "Fundido a negro", group: "Fundidos" },
  { kind: "dipToWhite", label: "Fundido a blanco", group: "Fundidos" },
  { kind: "blurDissolve", label: "Fundido desenfocado", group: "Fundidos" },
  { kind: "flash", label: "Destello", group: "Fundidos" },
  { kind: "wipeRight", label: "Cortinilla a la derecha", group: "Cortinillas" },
  { kind: "wipeLeft", label: "Cortinilla a la izquierda", group: "Cortinillas" },
  { kind: "wipeDown", label: "Cortinilla hacia abajo", group: "Cortinillas" },
  { kind: "wipeUp", label: "Cortinilla hacia arriba", group: "Cortinillas" },
  { kind: "wipeDiagonal", label: "Cortinilla diagonal", group: "Cortinillas" },
  { kind: "clockWipe", label: "Reloj", group: "Cortinillas" },
  { kind: "blindsH", label: "Persianas horizontales", group: "Cortinillas" },
  { kind: "blindsV", label: "Persianas verticales", group: "Cortinillas" },
  { kind: "bars", label: "Barras", group: "Cortinillas" },
  { kind: "softWipeRight", label: "Cortinilla suave a la derecha", group: "Cortinillas" },
  { kind: "softWipeLeft", label: "Cortinilla suave a la izquierda", group: "Cortinillas" },
  { kind: "softWipeUp", label: "Cortinilla suave hacia arriba", group: "Cortinillas" },
  { kind: "softWipeDown", label: "Cortinilla suave hacia abajo", group: "Cortinillas" },
  { kind: "softWipeDiagonal", label: "Cortinilla suave diagonal", group: "Cortinillas" },
  { kind: "iris", label: "Iris", group: "Formas" },
  { kind: "diamond", label: "Rombo", group: "Formas" },
  { kind: "star", label: "Estrella", group: "Formas" },
  { kind: "heart", label: "Corazón", group: "Formas" },
  { kind: "hexagon", label: "Hexágono", group: "Formas" },
  { kind: "cross", label: "Cruz", group: "Formas" },
  { kind: "softIris", label: "Iris suave", group: "Formas" },
  { kind: "boxIn", label: "Caja", group: "Formas" },
  { kind: "doorsOpenH", label: "Abrir en horizontal", group: "Formas" },
  { kind: "doorsOpenV", label: "Abrir en vertical", group: "Formas" },
  { kind: "pushLeft", label: "Empujar a la izquierda", group: "Movimiento" },
  { kind: "pushRight", label: "Empujar a la derecha", group: "Movimiento" },
  { kind: "pushUp", label: "Empujar hacia arriba", group: "Movimiento" },
  { kind: "pushDown", label: "Empujar hacia abajo", group: "Movimiento" },
  { kind: "slideLeft", label: "Deslizar desde la derecha", group: "Movimiento" },
  { kind: "slideRight", label: "Deslizar desde la izquierda", group: "Movimiento" },
  { kind: "slideUp", label: "Deslizar desde abajo", group: "Movimiento" },
  { kind: "slideDown", label: "Deslizar desde arriba", group: "Movimiento" },
  { kind: "whipLeft", label: "Barrido rápido a la izquierda", group: "Movimiento" },
  { kind: "whipRight", label: "Barrido rápido a la derecha", group: "Movimiento" },
  { kind: "zoomIn", label: "Zoom", group: "Zoom y giro" },
  { kind: "zoomOut", label: "Alejar", group: "Zoom y giro" },
  { kind: "crossZoom", label: "Zoom cruzado", group: "Zoom y giro" },
  { kind: "spin", label: "Giro", group: "Zoom y giro" },
  { kind: "zoomSpin", label: "Zoom con giro", group: "Zoom y giro" },
  { kind: "punchZoom", label: "Zoom de impacto", group: "Zoom y giro" },
  { kind: "swipeLeft", label: "Barrido a la izquierda", group: "Dinámicas" },
  { kind: "swipeRight", label: "Barrido a la derecha", group: "Dinámicas" },
  { kind: "swipeUp", label: "Barrido hacia arriba", group: "Dinámicas" },
  { kind: "swipeDown", label: "Barrido hacia abajo", group: "Dinámicas" },
  { kind: "bounceUp", label: "Rebote desde abajo", group: "Dinámicas" },
  { kind: "bounceLeft", label: "Rebote lateral", group: "Dinámicas" },
  { kind: "stretch", label: "Estirar", group: "Dinámicas" },
  { kind: "flipH", label: "Voltear", group: "Dinámicas" },
  { kind: "flipV", label: "Voltear en vertical", group: "Dinámicas" },
  { kind: "glitch", label: "Fallo digital", group: "Efectos" },
  { kind: "rgbSplit", label: "Aberración cromática", group: "Efectos" },
  { kind: "shake", label: "Sacudida", group: "Efectos" },
  { kind: "lightLeak", label: "Fuga de luz", group: "Efectos" },
  { kind: "filmBurn", label: "Quemado de película", group: "Efectos" },
];

/** Orden de los grupos en los catálogos: primero las dinámicas, como en los editores de móvil. */
export const TRANSITION_GROUPS = ["Dinámicas", "Efectos", "Zoom y giro", "Fundidos", "Movimiento", "Cortinillas", "Formas"];

export const transitionLabel = (k: TransitionKind) => TRANSITIONS.find((t) => t.kind === k)?.label ?? k;

export const ANIMATIONS: Array<{ kind: AnimKind; label: string }> = [
  { kind: "none", label: "Ninguna" },
  { kind: "fade", label: "Aparecer" },
  { kind: "slideLeft", label: "Deslizar desde la izquierda" },
  { kind: "slideRight", label: "Deslizar desde la derecha" },
  { kind: "slideUp", label: "Deslizar desde arriba" },
  { kind: "slideDown", label: "Deslizar desde abajo" },
  { kind: "zoom", label: "Zoom" },
  { kind: "kenBurns", label: "Acercamiento lento (Ken Burns)" },
  { kind: "rotate", label: "Girar" },
  { kind: "bounce", label: "Rebote" },
  { kind: "blurIn", label: "Desenfocar" },
  { kind: "swing", label: "Balanceo" },
  { kind: "drop", label: "Caída" },
  { kind: "swipeIn", label: "Deslizar con desenfoque" },
  { kind: "stretchIn", label: "Estirar" },
  { kind: "flip", label: "Voltear" },
  { kind: "spiral", label: "Remolino" },
  { kind: "shake", label: "Temblor" },
  { kind: "glitch", label: "Fallo digital" },
];

/** Filtros: combinaciones de ajustes de color con nombre (se pueden retocar después). */
export const FILTERS: Array<{ id: string; label: string; color: Partial<ColorAdjust> }> = [
  { id: "none", label: "Original", color: {} },
  { id: "vivid", label: "Intenso", color: { saturation: 1.4, contrast: 1.15 } },
  { id: "warm", label: "Cálido", color: { temperature: 0.5, saturation: 1.1 } },
  { id: "cool", label: "Frío", color: { temperature: -0.5, saturation: 0.95 } },
  { id: "bw", label: "Blanco y negro", color: { saturation: 0, contrast: 1.1 } },
  { id: "noir", label: "Noir", color: { saturation: 0, contrast: 1.45, brightness: 0.95, vignette: 0.5 } },
  { id: "sepia", label: "Sepia", color: { sepia: 0.85, contrast: 1.05 } },
  { id: "vintage", label: "Vintage", color: { sepia: 0.35, saturation: 0.8, contrast: 0.9, brightness: 1.05, vignette: 0.45 } },
  { id: "faded", label: "Desvaído", color: { contrast: 0.78, saturation: 0.75, brightness: 1.06 } },
  { id: "cinema", label: "Cine", color: { contrast: 1.2, saturation: 0.85, temperature: -0.15, tint: 0.1, vignette: 0.35 } },
  { id: "sunset", label: "Atardecer", color: { temperature: 0.8, tint: 0.25, saturation: 1.2, contrast: 1.05 } },
  { id: "dream", label: "Sueño", color: { brightness: 1.1, contrast: 0.85, saturation: 1.15, blur: 0.002 } },
];

/** Efectos sencillos que se aplican con un clic. */
export const EFFECTS: Array<{ id: string; label: string; color: Partial<ColorAdjust> }> = [
  { id: "blur-soft", label: "Desenfoque suave", color: { blur: 0.004 } },
  { id: "blur-strong", label: "Desenfoque fuerte", color: { blur: 0.012 } },
  { id: "vignette", label: "Viñeta", color: { vignette: 0.6 } },
  { id: "invert-hue", label: "Colores invertidos", color: { hue: 180 } },
];

export const DEFAULT_TEXT: TextSpec = {
  content: "Tu título",
  font: "Inter",
  bold: true,
  italic: false,
  size: 0.09,
  color: "#ffffff",
  align: "center",
  lineHeight: 1.15,
  letterSpacing: 0,
  outline: 0,
  outlineColor: "#000000",
  shadow: true,
  shadowColor: "#000000",
  background: false,
  backgroundColor: "#000000",
  backgroundOpacity: 0.6,
};

export const FONTS = ["Inter", "Montserrat", "Playfair Display", "Oswald", "Bebas Neue", "Caveat"];

/** Plantillas de título: texto, estilo y posición. */
export const TITLE_PRESETS: Array<{ id: string; label: string; text: Partial<TextSpec>; look: LookData }> = [
  { id: "title", label: "Título", text: { content: "Tu título", size: 0.11 }, look: { animIn: { kind: "fade", frames: 15 }, animOut: { kind: "fade", frames: 15 } } },
  {
    id: "elegant",
    label: "Elegante",
    text: { content: "Un día en Lisboa", font: "Playfair Display", bold: false, italic: true, size: 0.1 },
    look: { animIn: { kind: "fade", frames: 20 }, animOut: { kind: "fade", frames: 20 } },
  },
  {
    id: "impact",
    label: "Impacto",
    text: { content: "IMPRESIONANTE", font: "Bebas Neue", size: 0.16, outline: 0.03 },
    look: { animIn: { kind: "zoom", frames: 12 }, animOut: { kind: "fade", frames: 10 } },
  },
  {
    id: "lower-third",
    label: "Rótulo inferior",
    text: { content: "Nombre Apellido\nCargo o descripción", font: "Montserrat", size: 0.045, align: "left", background: true, backgroundOpacity: 0.7, shadow: false },
    look: { transform: { x: -0.28, y: 0.32 }, animIn: { kind: "slideLeft", frames: 15 }, animOut: { kind: "fade", frames: 12 } },
  },
  {
    id: "subtitle",
    label: "Subtítulo",
    text: { content: "Escribe aquí el subtítulo", bold: false, size: 0.05, background: true, backgroundOpacity: 0.55, shadow: false },
    look: { transform: { y: 0.38 } },
  },
  {
    id: "handwritten",
    label: "Manuscrito",
    text: { content: "Recuerdos", font: "Caveat", size: 0.13, color: "#ffe9b0" },
    look: { animIn: { kind: "slideUp", frames: 18 }, animOut: { kind: "fade", frames: 15 } },
  },
  {
    id: "typewriter",
    label: "Máquina de escribir",
    text: { content: "Érase una vez…", font: "Inter", bold: false, size: 0.075, reveal: { kind: "typewriter", frames: 45 } },
    look: { animOut: { kind: "fade", frames: 12 } },
  },
  {
    id: "words",
    label: "Palabra a palabra",
    text: { content: "Cada palabra cuenta", font: "Montserrat", size: 0.085, reveal: { kind: "words", frames: 36 } },
    look: { animOut: { kind: "fade", frames: 12 } },
  },
  {
    id: "chapter",
    label: "Capítulo",
    text: { content: "CAPÍTULO 1", font: "Oswald", size: 0.08, letterSpacing: 0.15, background: true, backgroundOpacity: 0.85, color: "#ffd166", shadow: false },
    look: { animIn: { kind: "fade", frames: 12 }, animOut: { kind: "fade", frames: 12 } },
  },
  {
    id: "end",
    label: "Créditos finales",
    text: { content: "Gracias por ver\n\nDirección\nTu nombre", font: "Inter", bold: false, size: 0.055 },
    look: { animIn: { kind: "slideDown", frames: 20 } },
  },
];

// --- Efectos de vídeo (igual que `ClipEffect::apply` en style.rs) ---

/** Catálogo de efectos de vídeo continuos, en el orden en que se ofrecen. */
export const CLIP_EFFECTS: { kind: EffectKind; label: string; hint: string }[] = [
  { kind: "shake", label: "Temblor", hint: "Cámara en mano nerviosa" },
  { kind: "glitch", label: "Fallo digital", hint: "Ráfagas de saltos y colores separados" },
  { kind: "rgbPulse", label: "Aberración", hint: "Colores que se separan y se juntan" },
  { kind: "zoomPulse", label: "Pulso de zoom", hint: "Golpes de zoom a ritmo (120 por minuto)" },
  { kind: "heartbeat", label: "Latido", hint: "Un latido doble que se repite" },
  { kind: "blurPulse", label: "Desenfoque pulsante", hint: "Se desenfoca y se enfoca" },
  { kind: "flicker", label: "Parpadeo", hint: "Como una luz que falla" },
  { kind: "float", label: "Flotar", hint: "Sube, baja y se inclina suavemente" },
  { kind: "swing", label: "Balanceo", hint: "Se balancea a un lado y a otro" },
];

/** Suma un efecto al estado animado en el segundo `t` desde el inicio del clip. */
export function applyEffect(st: AnimatedState, e: ClipEffect, t: number): void {
  const TAU = 2 * Math.PI;
  const i = clamp(e.intensity, 0, 1);
  t *= clamp(e.speed, 0.1, 8);
  const fract = (v: number) => v - Math.floor(v);
  switch (e.kind) {
    case "shake": {
      const k = Math.floor(t * 12);
      st.dx += 0.02 * i * jitter(k, 1);
      st.dy += 0.02 * i * jitter(k, 2);
      st.rotation += 1.5 * i * jitter(k, 3);
      st.scale *= 1 + 0.04 * i;
      break;
    }
    case "glitch":
      if (fract(t * 1.5) < 0.18) {
        const k = jitter(Math.floor(t * 24), 4);
        st.dx += 0.03 * i * k;
        st.rgbSplit += 0.006 * i + 0.02 * i * Math.abs(k);
        st.stretch = [st.stretch[0] * (1 + 0.04 * i * k), st.stretch[1]];
      }
      break;
    case "rgbPulse":
      st.rgbSplit += 0.012 * i * (0.5 + 0.5 * Math.sin(TAU * 1.2 * t));
      break;
    case "zoomPulse":
      st.scale *= 1 + 0.08 * i * Math.exp(-8 * fract(t * 2));
      break;
    case "heartbeat": {
      const p = fract(t * 1.2);
      const bump = (c: number) => Math.exp(-(((p - c) / 0.05) ** 2));
      st.scale *= 1 + 0.06 * i * (bump(0.1) + 0.6 * bump(0.3));
      break;
    }
    case "blurPulse":
      st.blur = Math.hypot(st.blur, 0.01 * i * (0.5 - 0.5 * Math.cos(TAU * 0.8 * t)));
      break;
    case "flicker":
      st.opacity *= 1 - 0.5 * i * Math.max(0, jitter(Math.floor(t * 15), 5));
      break;
    case "float":
      st.dy += 0.015 * i * Math.sin(TAU * 0.4 * t);
      st.rotation += i * Math.sin(TAU * 0.27 * t);
      break;
    case "swing":
      st.rotation += 4 * i * Math.sin(TAU * 0.5 * t);
      break;
  }
}

/** `true` si el efecto desenfoca o separa colores. */
export const effectProcessesImage = (k: EffectKind) => k === "glitch" || k === "rgbPulse" || k === "blurPulse";
