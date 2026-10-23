import { defineStore } from "pinia";
import { reactive, ref } from "vue";
import type { Uuid } from "@/lib/types";

/** Preferencias y estado de reproducción compartidos por el monitor (medio y programa). */
export const usePlayback = defineStore("playback", () => {
  /** Medios cuyo original no se pudo reproducir en este equipo: se usa su proxy. */
  const nativeFailed = reactive(new Set<Uuid>());
  /** Reproducir siempre los proxies disponibles (equipos lentos o 4K). */
  const preferProxy = ref(false);
  const volume = ref(readVolume());
  const muted = ref(false);

  function setVolume(v: number) {
    volume.value = Math.min(1, Math.max(0, v));
    muted.value = volume.value === 0;
    try {
      localStorage.setItem("astra.preview.volume", String(volume.value));
    } catch {
      /* sin persistencia */
    }
  }

  return { nativeFailed, preferProxy, volume, muted, setVolume };
});

function readVolume(): number {
  try {
    const raw = localStorage.getItem("astra.preview.volume");
    const v = Number(raw);
    return raw != null && Number.isFinite(v) && v >= 0 && v <= 1 ? v : 0.9;
  } catch {
    return 0.9;
  }
}
