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

/** Destinos habituales: un clic deja formato, resolución y calidad listos. */
export type ExportPresetId = "youtube" | "social" | "small" | "edit" | "podcast";

export interface ExportPreset {
  id: ExportPresetId;
  label: string;
  hint: string;
  format: "mp4H264" | "movProres" | "mp3";
  quality: "high" | "balanced" | "small";
  /** Lado corto deseado (null = la resolución del proyecto). */
  shortSide: number | null;
}

export const EXPORT_PRESETS: ExportPreset[] = [
  { id: "youtube", label: "YouTube", hint: "MP4 H.264 en alta calidad, a la resolución del proyecto", format: "mp4H264", quality: "high", shortSide: null },
  { id: "social", label: "Redes sociales", hint: "TikTok, Reels, Shorts, Instagram: MP4 a 1080p, calidad equilibrada", format: "mp4H264", quality: "balanced", shortSide: 1080 },
  { id: "small", label: "WhatsApp o correo", hint: "MP4 a 720p y archivo pequeño, fácil de enviar", format: "mp4H264", quality: "small", shortSide: 720 },
  { id: "edit", label: "Seguir editando", hint: "MOV ProRes 422 sin apenas pérdida, para otro programa", format: "movProres", quality: "high", shortSide: null },
  { id: "podcast", label: "Solo audio", hint: "MP3 de alta calidad (podcast, música)", format: "mp3", quality: "high", shortSide: null },
];

/** Resolución (clave «ancho×alto») que corresponde a un preajuste. */
export function presetResolution(p: ExportPreset, choices: ResolutionChoice[]): string {
  const project = choices[0]!;
  if (p.shortSide == null) return project.key;
  const projectShort = Math.min(project.width, project.height);
  // Nunca se amplía: si el proyecto es más pequeño, se usa el del proyecto.
  if (p.shortSide >= projectShort) return project.key;
  return choices.find((r) => Math.min(r.width, r.height) === p.shortSide)?.key ?? project.key;
}
