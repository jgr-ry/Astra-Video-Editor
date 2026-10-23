import { defineStore } from "pinia";
import { reactive, watch } from "vue";

/** Tamaños de los paneles (px). Se recuerdan entre sesiones. */
export interface PanelLayout {
  library: number;
  inspector: number;
  timeline: number;
  libraryTree: number;
  libraryTreeVisible: boolean;
  thumbSize: number;
  libraryView: "grid" | "list";
}

export const DEFAULT_LAYOUT: PanelLayout = {
  library: 440,
  inspector: 320,
  timeline: 260,
  libraryTree: 168,
  libraryTreeVisible: true,
  thumbSize: 112,
  libraryView: "grid",
};

export const LIMITS = {
  library: [300, 760],
  inspector: [260, 520],
  timeline: [140, 560],
  libraryTree: [130, 280],
  thumbSize: [88, 220],
} as const;

const KEY = "astra.layout.v1";

function load(): PanelLayout {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...DEFAULT_LAYOUT, ...(JSON.parse(raw) as Partial<PanelLayout>) };
  } catch {
    /* almacenamiento no disponible: se usa la distribución predeterminada */
  }
  return { ...DEFAULT_LAYOUT };
}

export const useLayout = defineStore("layout", () => {
  const sizes = reactive<PanelLayout>(load());

  watch(
    sizes,
    (v) => {
      try {
        localStorage.setItem(KEY, JSON.stringify(v));
      } catch {
        /* no persistente: sin consecuencias */
      }
    },
    { deep: true },
  );

  function set<K extends keyof typeof LIMITS>(key: K, value: number) {
    const [min, max] = LIMITS[key];
    sizes[key] = Math.round(Math.min(max, Math.max(min, value)));
  }

  function reset() {
    Object.assign(sizes, DEFAULT_LAYOUT);
  }

  function resetOne<K extends keyof typeof LIMITS>(key: K) {
    sizes[key] = DEFAULT_LAYOUT[key];
  }

  return { sizes, set, reset, resetOne };
});
