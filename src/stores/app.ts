import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "@/lib/api";
import type { AppSettings, CacheInfo, Capabilities, ProjectTemplate, RecentProject, RecoveryInfo } from "@/lib/types";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  accentColor: "#5b8cff",
  autosaveEnabled: true,
  autosaveIntervalSecs: 120,
  autoProxy: true,
  reduceMotion: false,
  checkUpdates: true,
  autoUpdate: true,
  favorites: [],
};

/** Estado global de la aplicación: capacidades, ajustes y datos de bienvenida. */
export const useApp = defineStore("app", () => {
  const capabilities = ref<Capabilities | null>(null);
  const settings = ref<AppSettings>({ ...DEFAULT_SETTINGS });
  const templates = ref<ProjectTemplate[]>([]);
  const recent = ref<RecentProject[]>([]);
  const recoveries = ref<RecoveryInfo[]>([]);
  const cache = ref<CacheInfo | null>(null);
  const ready = ref(false);

  const ffmpegMissing = computed(() => capabilities.value != null && !capabilities.value.ffmpegVersion);

  async function init() {
    const [caps, s, t, r, rec] = await Promise.all([
      api.appInfo(),
      api.getSettings(),
      api.listTemplates(),
      api.recentProjects(),
      api.listRecoveries(),
    ]);
    capabilities.value = caps;
    settings.value = s;
    templates.value = t;
    recent.value = r;
    recoveries.value = rec;
    applyAppearance(s);
    ready.value = true;
    // Los codificadores se detectan en segundo plano: vuelve a preguntar en unos segundos.
    if (!caps.encoders) window.setTimeout(refreshCapabilities, 4000);
  }

  async function refreshCapabilities() {
    capabilities.value = await api.appInfo();
    if (!capabilities.value.encoders) window.setTimeout(refreshCapabilities, 4000);
  }

  async function refreshWelcome() {
    [recent.value, recoveries.value] = await Promise.all([api.recentProjects(), api.listRecoveries()]);
  }

  async function updateSettings(patch: Partial<AppSettings>) {
    const next = { ...settings.value, ...patch };
    applyAppearance(next); // respuesta inmediata
    settings.value = await api.updateSettings(next);
    applyAppearance(settings.value);
  }

  // --- Favoritos (transiciones, animaciones y efectos) ---
  const favorites = computed(() => new Set(settings.value.favorites ?? []));
  const isFavorite = (id: string) => favorites.value.has(id);
  async function toggleFavorite(id: string) {
    const cur = settings.value.favorites ?? [];
    await updateSettings({ favorites: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id] });
  }

  async function removeRecent(path: string) {
    recent.value = await api.removeRecent(path);
  }

  async function loadCache() {
    cache.value = await api.cacheInfo();
  }

  async function clearCache() {
    cache.value = await api.clearCache();
  }

  return {
    capabilities,
    settings,
    templates,
    recent,
    recoveries,
    cache,
    ready,
    ffmpegMissing,
    init,
    refreshCapabilities,
    refreshWelcome,
    updateSettings,
    favorites,
    isFavorite,
    toggleFavorite,
    removeRecent,
    loadCache,
    clearCache,
  };
});

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
let currentTheme: AppSettings["theme"] = "dark";
systemDark.addEventListener("change", () => {
  if (currentTheme === "system") setThemeAttr("system");
});

function setThemeAttr(theme: AppSettings["theme"]) {
  const resolved = theme === "system" ? (systemDark.matches ? "dark" : "light") : theme;
  document.documentElement.dataset.theme = resolved;
}

export function applyAppearance(s: AppSettings) {
  currentTheme = s.theme;
  setThemeAttr(s.theme);
  const root = document.documentElement;
  root.style.setProperty("--accent", s.accentColor);
  root.style.setProperty("--on-accent", readableOn(s.accentColor));
  root.dataset.reduceMotion = String(s.reduceMotion);
}

/** Texto blanco o casi negro según el brillo del acento (contraste legible). */
export function readableOn(hex: string): string {
  const m = /^#([0-9a-f]{6})$/i.exec(hex);
  if (!m) return "#ffffff";
  const n = parseInt(m[1]!, 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luminance > 0.45 ? "#121214" : "#ffffff";
}
