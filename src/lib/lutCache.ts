// Tablas de las LUT del proyecto para la vista previa: se piden al núcleo (que
// lee el `.cube` igual que al exportar) la primera vez y se guardan.

import { markRaw, reactive } from "vue";
import { api } from "./api";
import { gpuLut, type GpuLut } from "./chromaGl";
import { logError } from "./log";
import type { Uuid } from "./types";

const tables = reactive(new Map<Uuid, GpuLut | "loading" | "error">());

/** Tabla de una LUT, o `null` mientras se carga (o si no se pudo leer). */
export function lutFor(id: Uuid): GpuLut | null {
  const v = tables.get(id);
  if (v === undefined) {
    tables.set(id, "loading");
    api
      .lutTable(id)
      .then((t) => tables.set(id, markRaw(gpuLut(id, t))))
      .catch((e) => {
        tables.set(id, "error");
        logError(`No se pudo leer la LUT: ${e instanceof Error ? e.message : String(e)}`);
      });
    return null;
  }
  return typeof v === "object" ? v : null;
}

/** Olvida una tabla (p. ej. al quitar la LUT del proyecto). */
export function forgetLut(id: Uuid) {
  tables.delete(id);
}
