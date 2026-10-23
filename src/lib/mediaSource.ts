// Qué archivo reproduce la vista previa para un medio: el original o su proxy.

import { fileUrl } from "./api";
import type { MediaItem, MediaRuntime, Uuid } from "./types";

export interface PlayableSource {
  url: string;
  proxy: boolean;
}

/**
 * Devuelve la fuente reproducible, o `null` si hace falta un proxy que aún no existe
 * (o si el archivo no está disponible).
 */
export function pickSource(
  item: MediaItem,
  runtime: MediaRuntime | undefined,
  opts: { preferProxy: boolean; nativeFailed: Set<Uuid> },
): PlayableSource | null {
  if (!runtime?.online) return null;
  const needProxy = runtime.preview === "needsProxy" || opts.nativeFailed.has(item.id) || (opts.preferProxy && !!runtime.proxy);
  if (needProxy) return runtime.proxy ? { url: fileUrl(runtime.proxy), proxy: true } : null;
  return { url: fileUrl(item.path), proxy: false };
}

export const MEDIA_ERRORS: Record<number, string> = {
  1: "carga interrumpida",
  2: "error de red o de lectura",
  3: "error de decodificación",
  4: "formato no compatible",
};

export function mediaErrorReason(el: HTMLMediaElement): string {
  const err = el.error;
  if (!err) return "motivo desconocido";
  return `${MEDIA_ERRORS[err.code] ?? `código ${err.code}`}${err.message ? `: ${err.message}` : ""}`;
}
