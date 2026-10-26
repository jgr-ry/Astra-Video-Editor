// Imágenes de los textos para la vista previa. Las rasteriza el núcleo (las
// mismas que usará la exportación) y aquí se recuerdan por contenido.

import { reactive } from "vue";
import { api, fileUrl } from "./api";
import { logError } from "./log";
import type { TextPreview, TextSpec } from "./types";

export interface ReadyText extends TextPreview {
  url: string;
}

const cache = reactive(new Map<string, ReadyText | null>());
const pending = new Set<string>();

/** La aparición no cambia la imagen: se quita antes de pedirla (y de la clave). */
const still = (spec: TextSpec): TextSpec => {
  const { reveal: _r, ...rest } = spec;
  return rest;
};
const keyOf = (spec: TextSpec, frameHeight: number) => `${frameHeight}|${JSON.stringify(still(spec))}`;

/**
 * Imagen lista de un texto, o `undefined` mientras se genera (la función es
 * reactiva: quien la use se actualiza cuando llega).
 */
export function textPreview(spec: TextSpec, frameHeight: number, slot: string): ReadyText | undefined {
  const key = keyOf(spec, frameHeight);
  const hit = cache.get(key);
  if (hit) {
    lastBySlot.set(slot, hit);
    return hit;
  }
  if (hit === undefined && !pending.has(key)) {
    pending.add(key);
    api
      .textPreview(still(spec), frameHeight)
      .then((p) => cache.set(key, { ...p, url: fileUrl(p.path) }))
      .catch((e) => {
        logError(`No se pudo dibujar el texto: ${String(e)}`);
        cache.set(key, null);
      })
      .finally(() => pending.delete(key));
  }
  // Mientras llega la nueva, se muestra la última de ese mismo clip para no parpadear al teclear.
  return lastBySlot.get(slot);
}

const lastBySlot = new Map<string, ReadyText>();
