// Actualizaciones: las busca, descarga, comprueba e instala el núcleo (src-tauri/src/updates.rs).
// Aquí solo están los tipos y los textos.

export const REPO = "jgr-ry/Astra-Video-Editor";
export const RELEASES_URL = `https://github.com/${REPO}/releases`;

export interface UpdateInfo {
  current: string;
  /** Esta copia puede actualizarse sola (la instalada con el .exe). */
  supported: boolean;
  /** Recién actualizada a esta versión. */
  updatedTo: string | null;
}

export interface UpdateAvailable {
  version: string;
  /** Novedades en texto, una por línea. */
  notes: string | null;
  date: string | null;
}

export type UpdateProgress = { kind: "downloading"; done: number; total: number } | { kind: "installing" };

const REASONS: Record<string, string> = {
  network: "No hay conexión con GitHub. Comprueba tu conexión a internet.",
  server: "GitHub no responde bien ahora mismo. Inténtalo más tarde.",
  noRelease: "Todavía no hay versiones publicadas.",
  noBuild: "La última versión aún no tiene instalador. Vuelve a mirar en un rato.",
  corrupt: "La descarga llegó dañada y no se ha instalado. Tu versión sigue intacta.",
  disk: "No hay espacio o permiso para guardar la descarga.",
  install: "No se pudo abrir el instalador. Tu versión sigue intacta.",
  noUpdate: "Ya no hay ninguna actualización pendiente.",
  busy: "Ya se está buscando o instalando una actualización.",
  unsaved: "Tienes cambios sin guardar. Guarda el proyecto y vuelve a intentarlo.",
  jobsRunning: "Hay una exportación en marcha. Espera a que termine.",
  otherWindow: "Hay otra ventana de Astra Video Editor abierta. Ciérrala y vuelve a intentarlo.",
  unsupported: "Esta copia no se puede actualizar sola. Descarga la versión nueva desde GitHub.",
};

/** Explica un código de error del núcleo. */
export function updateReason(e: unknown): string {
  const code = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  return REASONS[code] ?? "No se pudo completar la actualización.";
}

/** Página de una versión, para leer sus novedades. */
export function releasePage(version: string): string {
  return /^[\w.+-]+$/.test(version) ? `${RELEASES_URL}/tag/v${version}` : RELEASES_URL;
}
