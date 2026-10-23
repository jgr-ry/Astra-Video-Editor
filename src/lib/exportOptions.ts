// Utilidades del diálogo de exportación (sin estado, probadas con Vitest).

export interface ResolutionChoice {
  key: string;
  width: number;
  height: number;
  label: string;
}

const SHORT_SIDES = [2160, 1440, 1080, 720, 540, 480, 360];

const even = (n: number) => Math.max(16, Math.round(n / 2) * 2);

/**
 * Resoluciones con la misma relación de aspecto que el proyecto: la del
 * proyecto primero y después las habituales (4K, 1440p, 1080p…), sin repetir.
 */
export function resolutionChoices(width: number, height: number): ResolutionChoice[] {
  const short = Math.min(width, height);
  const out: ResolutionChoice[] = [{ key: `${width}x${height}`, width, height, label: `${width} × ${height} (proyecto)` }];
  for (const s of SHORT_SIDES) {
    const k = s / short;
    const w = even(width * k);
    const h = even(height * k);
    if (out.some((r) => r.width === w && r.height === h)) continue;
    const name = s === 2160 ? " (4K)" : s === 1440 ? " (2K)" : "";
    out.push({ key: `${w}x${h}`, width: w, height: h, label: `${w} × ${h}${name}` });
  }
  // De mayor a menor, con la del proyecto en su sitio.
  return [out[0]!, ...out.slice(1).sort((a, b) => b.width * b.height - a.width * a.height)];
}

/** Quita los caracteres que Windows no admite en nombres de archivo. */
export function sanitizeFileName(name: string): string {
  return name
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/[. ]+$/, "")
    .slice(0, 180);
}

/** Une carpeta y archivo con el separador que ya use la carpeta. */
export function joinPath(folder: string, file: string): string {
  const sep = folder.includes("\\") ? "\\" : "/";
  return folder.endsWith(sep) ? folder + file : folder + sep + file;
}
