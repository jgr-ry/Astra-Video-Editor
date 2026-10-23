import { defineStore } from "pinia";
import { shallowRef } from "vue";

export interface DialogButton<T extends string = string> {
  id: T;
  label: string;
  kind?: "primary" | "danger" | "default";
}

export interface DialogRequest {
  title: string;
  message?: string;
  detail?: string;
  buttons: DialogButton[];
  /** Botón que se elige al pulsar Esc o cerrar. */
  cancelId: string;
  resolve: (id: string) => void;
}

/** Diálogos modales de confirmación que devuelven el botón elegido. */
export const useDialogs = defineStore("dialogs", () => {
  const current = shallowRef<DialogRequest | null>(null);
  const queue: DialogRequest[] = [];

  function ask<T extends string>(req: { title: string; message?: string; detail?: string; buttons: DialogButton<T>[]; cancelId: T }): Promise<T> {
    return new Promise<T>((resolve) => {
      const request: DialogRequest = { ...req, resolve: (id) => resolve(id as T) };
      if (current.value) queue.push(request);
      else current.value = request;
    });
  }

  function answer(id: string) {
    const req = current.value;
    current.value = queue.shift() ?? null;
    req?.resolve(id);
  }

  return { current, ask, answer };
});
