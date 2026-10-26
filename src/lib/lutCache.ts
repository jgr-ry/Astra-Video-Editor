// Tablas de las LUT del proyecto para la vista previa: se piden al núcleo (que
// lee el `.cube` igual que al exportar) la primera vez y se guardan.

import { markRaw, reactive } from "vue";
import { api } from "./api";
import { gpuLut, type GpuLut } from "./chromaGl";
import { logError } from "./log";
import type { Uuid } from "./types";

const tables = reactive(new Map<Uuid, GpuLut | "loading" | { error: number }>());
/** Tras un fallo (archivo ausente…), se vuelve a intentar pasado este tiempo. */
const RETRY_MS = 4000;

/** Tabla de una LUT, o `null` mientras se carga (o si no se pudo leer). */
export function lutFor(id: Uuid): GpuLut | null {
  const v = tables.get(id);
  if (v === undefined || (typeof v === "object" && "error" in v && Date.now() - v.error > RETRY_MS)) {
    tables.set(id, "loading");
    api
      .lutTable(id)
      .then((t) => tables.set(id, markRaw(gpuLut(id, t))))
      .catch((e) => {
        tables.set(id, { error: Date.now() });
        logError(`No se pudo leer la LUT: ${e instanceof Error ? e.message : String(e)}`);
      });
    return null;
  }
  return typeof v === "object" && !("error" in v) ? v : null;
}

/** `true` si la última vez no se pudo leer el archivo de la LUT. */
export function lutMissing(id: Uuid): boolean {
  const v = tables.get(id);
  return typeof v === "object" && "error" in v;
}

/** Olvida una tabla (p. ej. al quitar la LUT del proyecto). */
export function forgetLut(id: Uuid) {
  tables.delete(id);
}
