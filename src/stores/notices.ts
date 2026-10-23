import { defineStore } from "pinia";
import { ref } from "vue";
import type { NoticeLevel } from "@/lib/types";
import { AstraError } from "@/lib/api";
import { logError } from "@/lib/log";

export interface Toast {
  id: number;
  level: NoticeLevel | "success";
  title: string;
  detail?: string | null;
  action?: { label: string; run: () => void };
}

let nextId = 1;

/** Avisos breves en la esquina inferior derecha. */
export const useNotices = defineStore("notices", () => {
  const toasts = ref<Toast[]>([]);

  function push(t: Omit<Toast, "id">, timeoutMs?: number): number {
    const id = nextId++;
    toasts.value = [...toasts.value.slice(-4), { ...t, id }];
    const ms = timeoutMs ?? (t.level === "error" ? 10_000 : t.action ? 8_000 : 5_000);
    window.setTimeout(() => dismiss(id), ms);
    return id;
  }

  function dismiss(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }

  /** Muestra un error del núcleo (o cualquier excepción) de forma comprensible. */
  function error(e: unknown, title = "No se pudo completar la operación") {
    if (e instanceof AstraError && e.code === "cancelled") return;
    const detail = e instanceof Error ? e.message : String(e);
    logError(`${title}: ${detail}`);
    push({ level: "error", title, detail });
  }

  return { toasts, push, dismiss, error };
});
