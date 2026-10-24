import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "@/lib/api";
import type { JobEvent, JobInfo, Uuid } from "@/lib/types";

/** Trabajos en segundo plano, alimentados por los eventos del núcleo. */
export const useJobs = defineStore("jobs", () => {
  const jobs = ref<Map<Uuid, JobInfo>>(new Map());
  /** Trabajos terminados recientemente (para el panel de actividad). */
  const history = ref<JobInfo[]>([]);
  const listeners = new Map<Uuid, Array<(job: JobInfo) => void>>();
  /** Últimos trabajos terminados: el aviso de «terminado» puede llegar antes que la
   *  respuesta del comando que lo lanzó, y quien espera aún no se ha apuntado. */
  const finished = new Map<Uuid, JobInfo>();

  const active = computed(() => [...jobs.value.values()].filter((j) => j.state === "queued" || j.state === "running"));
  const visible = computed(() =>
    // Las miniaturas y formas de onda son muy frecuentes y rápidas: no saturan la lista.
    active.value.filter((j) => j.kind !== "thumbnail" && j.kind !== "waveform" && j.kind !== "filmstrip"),
  );
  const backgroundCount = computed(() => active.value.length - visible.value.length);

  /** Progreso global aproximado de los trabajos visibles (para el indicador). */
  const overallProgress = computed(() => {
    const list = visible.value.filter((j) => j.progress != null);
    if (!list.length) return null;
    return list.reduce((s, j) => s + (j.progress ?? 0), 0) / list.length;
  });

  function apply(e: JobEvent) {
    const map = new Map(jobs.value);
    switch (e.type) {
      case "queued": {
        const { type: _t, ...info } = e;
        map.set(info.id, info);
        break;
      }
      case "started": {
        const j = map.get(e.id);
        if (j) map.set(e.id, { ...j, state: "running" });
        break;
      }
      case "progress": {
        const j = map.get(e.id);
        if (j) map.set(e.id, { ...j, progress: e.progress, message: e.message ?? j.message });
        break;
      }
      case "finished": {
        const j = map.get(e.id);
        const base: JobInfo = j ?? { id: e.id, kind: "analyze", label: "", state: "running", progress: null, message: null, mediaId: null };
        const done: JobInfo = {
          ...base,
          state: e.outcome.status,
          progress: e.outcome.status === "succeeded" ? 1 : base.progress,
          error: e.outcome.status === "failed" ? e.outcome.error : undefined,
        };
        map.delete(e.id);
        if (j && done.kind !== "thumbnail" && done.kind !== "waveform" && done.kind !== "filmstrip") {
          history.value = [done, ...history.value].slice(0, 20);
        }
        finished.set(e.id, done);
        if (finished.size > 300) finished.delete(finished.keys().next().value!);
        listeners.get(e.id)?.forEach((cb) => cb(done));
        listeners.delete(e.id);
        break;
      }
    }
    jobs.value = map;
  }

  /** Espera a que termine un trabajo concreto. */
  function whenFinished(id: Uuid): Promise<JobInfo> {
    const done = finished.get(id);
    if (done) return Promise.resolve(done);
    return new Promise((resolve) => {
      const list = listeners.get(id) ?? [];
      list.push(resolve);
      listeners.set(id, list);
    });
  }

  function forMedia(mediaId: Uuid, kind: JobInfo["kind"]): JobInfo | undefined {
    return active.value.find((j) => j.mediaId === mediaId && j.kind === kind);
  }

  async function cancel(id: Uuid) {
    await api.cancelJob(id);
  }

  function clearHistory() {
    history.value = [];
  }

  return { jobs, history, active, visible, backgroundCount, overallProgress, apply, whenFinished, forMedia, cancel, clearHistory };
});
