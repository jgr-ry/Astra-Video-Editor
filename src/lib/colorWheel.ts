// Conversión entre los valores por canal [R, G, B] de una rueda de color y lo que se
// ve en ella: el nivel (la media de los tres) y el punto (x, y en −1…1, y hacia abajo)
// que indica hacia qué tono se desplaza el color.

export type Rgb = [number, number, number];

export interface WheelScale {
  /** Valor neutro de cada canal (0 para la elevación, 1 para gamma y ganancia). */
  neutral: number;
  /** Desplazamiento de color en el borde de la rueda. */
  range: number;
  /** Gamma: en escala logarítmica (el doble y la mitad son simétricos). */
  log?: boolean;
}

// Ángulos del rojo, el verde y el azul en la rueda (en el sentido del reloj desde
// arriba), los mismos que el degradado cónico del fondo.
const PHI = [0, (2 * Math.PI) / 3, (4 * Math.PI) / 3] as const;

const toLin = (s: WheelScale, v: number) => (s.log ? Math.log2(Math.max(1e-6, v)) : v);
const fromLin = (s: WheelScale, v: number) => (s.log ? 2 ** v : v);

/** Nivel (desde el neutro) y punto de unos valores por canal. */
export function wheelSplit(v: Rgb, s: WheelScale): { level: number; x: number; y: number } {
  const l = v.map((c) => toLin(s, c));
  const m = (l[0]! + l[1]! + l[2]!) / 3;
  const d = l.map((c) => c - m);
  // d_k = A·cos(a − φ_k)  ⇒  A·cos a = ⅔·Σ d_k cos φ_k y A·sin a = ⅔·Σ d_k sin φ_k.
  const ac = (2 / 3) * d.reduce((acc, c, k) => acc + c * Math.cos(PHI[k]!), 0);
  const as = (2 / 3) * d.reduce((acc, c, k) => acc + c * Math.sin(PHI[k]!), 0);
  return { level: m - toLin(s, s.neutral), x: as / s.range, y: -ac / s.range };
}

/** Valores por canal de un nivel y un punto (el punto se limita al borde de la rueda). */
export function wheelJoin(level: number, x: number, y: number, s: WheelScale): Rgb {
  const r = Math.hypot(x, y);
  const a = Math.atan2(x, -y);
  const amp = Math.min(1, r) * s.range;
  const base = toLin(s, s.neutral) + level;
  return PHI.map((p) => Math.round(fromLin(s, base + amp * Math.cos(a - p)) * 10000) / 10000) as Rgb;
}
