import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, events, runningCalls } from "@/lib/api";
import { modalOpen } from "@/lib/keys";
import { releasePage, updateReason, type UpdateAvailable, type UpdateInfo, type UpdateProgress } from "@/lib/updates";
import { useNotices } from "@/stores/notices";
import { useTimeline } from "@/stores/timeline";
import { useUi } from "@/stores/ui";

/** Versión nueva: qué hay, cómo va la descarga y qué falló. */
export const useUpdates = defineStore("updates", () => {
  const notices = useNotices();
  const ui = useUi();
  const timeline = useTimeline();

  const info = ref<UpdateInfo | null>(null);
  const available = ref<UpdateAvailable | null>(null);
  const checking = ref(false);
  const upToDate = ref(false);
  const progress = ref<UpdateProgress | null>(null);
  const error = ref<string | null>(null);
  const percent = computed(() => {
    const p = progress.value;
    return p?.kind === "downloading" && p.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null;
  });

  async function start(): Promise<() => void> {
    const offs = [
      await events.onUpdateAvailable((u) => {
        available.value = u;
        notices.push(
          {
            level: "info",
            title: `Astra Video Editor ${u.version} está disponible`,
            detail: u.auto ? "Se instalará sola cuando no estés usando el equipo." : null,
            action: info.value?.supported === false ? { label: "Ver", run: () => ui.openSettings("updates") } : { label: "Instalar ahora", run: () => (ui.openSettings("updates"), void install()) },
          },
          15_000,
        );
      }),
      await events.onUpdateProgress((p) => (progress.value = p)),
    ];
    info.value = await api.updateInfo().catch(() => null);
    const updated = info.value?.updatedTo;
    if (updated) {
      notices.push(
        { level: "success", title: `Astra Video Editor se ha actualizado a la versión ${updated}`, action: { label: "Ver novedades", run: () => void openUrl(releasePage(updated)) } },
        15_000,
      );
    }
    // El núcleo solo instala por su cuenta tras varios minutos sin nadie: con avisarle cada pocos segundos basta.
    let held: boolean | null = null;
    const tell = () => {
      const now = modalOpen() || ui.busy != null || timeline.playing || runningCalls() > 0;
      if (now === held) return;
      held = now;
      api.updateHold(now).catch(() => (held = null));
    };
    tell();
    const timer = window.setInterval(tell, 10_000);
    return () => {
      window.clearInterval(timer);
      offs.forEach((off) => off());
    };
  }

  async function check() {
    checking.value = true;
    error.value = null;
    upToDate.value = false;
    try {
      available.value = await api.updateCheck();
      upToDate.value = !available.value;
    } catch (e) {
      error.value = updateReason(e);
    } finally {
      checking.value = false;
    }
  }

  async function install() {
    if (progress.value) return;
    error.value = null;
    progress.value = { kind: "downloading", done: 0, total: 0 };
    try {
      await api.updateInstall(); // Si sale bien, la aplicación se cierra y se vuelve a abrir.
    } catch (e) {
      progress.value = null;
      error.value = updateReason(e);
    }
  }

  return { info, available, checking, upToDate, progress, percent, error, start, check, install };
});
