// Caché de formas de onda ya descargadas del núcleo (por huella del archivo).

import { api } from "./api";
import { parseWaveform, type Waveform } from "./waveform";
import type { MediaItem } from "./types";

const cache = new Map<string, Promise<Waveform>>();
const MAX_ENTRIES = 200;

export function loadWaveform(item: MediaItem): Promise<Waveform> {
  const key = item.fingerprint.hash;
  let p = cache.get(key);
  if (!p) {
    p = api.waveform(item.id).then(parseWaveform);
    p.catch(() => cache.delete(key));
    cache.set(key, p);
    if (cache.size > MAX_ENTRIES) cache.delete(cache.keys().next().value!);
  }
  return p;
}
