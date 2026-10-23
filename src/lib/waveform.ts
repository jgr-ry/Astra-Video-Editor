// Lectura y dibujo de las formas de onda precalculadas (formato AWF1 de astra-core).

export interface Waveform {
  peaksPerSecond: number;
  /** Pares intercalados mínimo/máximo en el rango −128…127. */
  peaks: Int8Array;
  count: number;
}

export function parseWaveform(buffer: ArrayBuffer): Waveform {
  const view = new DataView(buffer);
  if (buffer.byteLength < 16) throw new Error("forma de onda demasiado corta");
  const magic = String.fromCharCode(view.getUint8(0), view.getUint8(1), view.getUint8(2), view.getUint8(3));
  if (magic !== "AWF1") throw new Error("formato de forma de onda desconocido");
  const peaksPerSecond = view.getUint32(4, true);
  const count = Number(view.getBigUint64(8, true));
  if (buffer.byteLength !== 16 + count * 2) throw new Error("forma de onda dañada");
  return { peaksPerSecond, peaks: new Int8Array(buffer, 16, count * 2), count };
}

/**
 * Reduce la forma de onda a `columns` columnas: para cada una, el mínimo y el
 * máximo (normalizados a −1…1) del tramo `[start, end)` en segundos.
 */
export function bucketize(w: Waveform, columns: number, start = 0, end?: number): Float32Array {
  const out = new Float32Array(columns * 2);
  const total = w.count / w.peaksPerSecond;
  const from = Math.max(0, start) * w.peaksPerSecond;
  const to = Math.min(end ?? total, total) * w.peaksPerSecond;
  const span = Math.max(0, to - from);
  for (let c = 0; c < columns; c++) {
    const a = Math.floor(from + (span * c) / columns);
    const b = Math.max(a + 1, Math.floor(from + (span * (c + 1)) / columns));
    let lo = 0;
    let hi = 0;
    for (let i = a; i < b && i < w.count; i++) {
      const l = w.peaks[i * 2]!;
      const h = w.peaks[i * 2 + 1]!;
      if (l < lo) lo = l;
      if (h > hi) hi = h;
    }
    out[c * 2] = lo / 128;
    out[c * 2 + 1] = hi / 127;
  }
  return out;
}

export function drawWaveform(
  canvas: HTMLCanvasElement,
  w: Waveform,
  color: string,
  opts: { start?: number; end?: number; progress?: number; progressColor?: string } = {},
): void {
  const dpr = window.devicePixelRatio || 1;
  const width = Math.max(1, Math.round(canvas.clientWidth * dpr));
  const height = Math.max(1, Math.round(canvas.clientHeight * dpr));
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, width, height);
  const columns = Math.max(1, Math.floor(width / dpr));
  const data = bucketize(w, columns, opts.start, opts.end);
  const mid = height / 2;
  const colW = width / columns;
  const split = opts.progress != null ? opts.progress * columns : -1;
  for (let c = 0; c < columns; c++) {
    const lo = data[c * 2]!;
    const hi = data[c * 2 + 1]!;
    const top = mid - hi * mid * 0.92;
    const bottom = mid - lo * mid * 0.92;
    ctx.fillStyle = c < split && opts.progressColor ? opts.progressColor : color;
    ctx.fillRect(c * colW, top, Math.max(1, colW - (colW > 2 ? 0.5 * dpr : 0)), Math.max(dpr, bottom - top));
  }
}
