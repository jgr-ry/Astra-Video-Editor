// Envía los errores de la interfaz al registro técnico de la aplicación
// (el mismo archivo que usa el núcleo), además de a la consola.

import { error as pluginError, warn as pluginWarn } from "@tauri-apps/plugin-log";

export function logError(message: string): void {
  console.error(message);
  pluginError(message).catch(() => {
    /* sin registro disponible (p. ej. en pruebas) */
  });
}

export function logWarn(message: string): void {
  console.warn(message);
  pluginWarn(message).catch(() => {});
}
