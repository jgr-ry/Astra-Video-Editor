// Flujos de usuario que combinan varios pasos (diálogos del sistema,
// confirmaciones y llamadas al núcleo).

import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, AstraError } from "./api";
import { formatRelative } from "./format";
import { AUDIO_EXTENSIONS, IMAGE_EXTENSIONS, VIDEO_EXTENSIONS } from "./extensions";
import type { DenoiseStrength, ProjectSettings, RecoveryInfo, Uuid } from "./types";
import { useApp } from "@/stores/app";
import { useDialogs } from "@/stores/dialogs";
import { useJobs } from "@/stores/jobs";
import { useNotices } from "@/stores/notices";
import { useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import { useTimeline } from "@/stores/timeline";
import { forgetLut } from "./lutCache";

const PROJECT_FILTER = [{ name: "Proyecto de Astra", extensions: ["astra"] }];

type Proceed = "proceed" | "cancel";

/**
 * Si hay cambios sin guardar, pregunta qué hacer. Devuelve "proceed" cuando se
 * puede continuar (guardado o descartado) y deja el proyecto listo para sustituirse.
 */
export async function resolveUnsaved(action = "continuar"): Promise<Proceed> {
  const project = useProject();
  const snap = project.snapshot;
  if (!snap?.dirty) return "proceed";
  const choice = await useDialogs().ask({
    title: `¿Guardar los cambios de «${snap.project.name}»?`,
    message: `Si no los guardas, se perderán al ${action}.`,
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "discard", label: "No guardar" },
      { id: "save", label: "Guardar", kind: "primary" },
    ],
    cancelId: "cancel",
  });
  if (choice === "cancel") return "cancel";
  if (choice === "save") return (await saveProject()) ? "proceed" : "cancel";
  await api.closeProject(true);
  project.apply(null);
  return "proceed";
}

export async function saveProject(): Promise<boolean> {
  const project = useProject();
  if (!project.snapshot) return false;
  if (!project.snapshot.path) return saveProjectAs();
  const ok = await project.run(api.saveProject, "No se pudo guardar el proyecto");
  if (ok) useNotices().push({ level: "success", title: "Proyecto guardado" }, 2500);
  return ok;
}

export async function saveProjectAs(): Promise<boolean> {
  const project = useProject();
  if (!project.snapshot) return false;
  const path = await saveDialog({
    title: "Guardar proyecto",
    defaultPath: `${project.snapshot.project.name}.astra`,
    filters: PROJECT_FILTER,
  });
  if (!path) return false;
  const ok = await project.run(() => api.saveProjectAs(path), "No se pudo guardar el proyecto");
  if (ok) {
    useNotices().push({ level: "success", title: "Proyecto guardado" }, 2500);
    void useApp().refreshWelcome();
  }
  return ok;
}

export async function createProject(name: string, settings: ProjectSettings): Promise<boolean> {
  if ((await resolveUnsaved("crear un proyecto nuevo")) === "cancel") return false;
  return useProject().run(() => api.newProject(name, settings), "No se pudo crear el proyecto");
}

export async function openProjectDialog(): Promise<void> {
  if ((await resolveUnsaved("abrir otro proyecto")) === "cancel") return;
  const path = await openDialog({ title: "Abrir proyecto", multiple: false, directory: false, filters: PROJECT_FILTER });
  if (typeof path === "string") await openProjectPath(path, true);
}

export async function openProjectPath(path: string, alreadyConfirmed = false): Promise<void> {
  if (!alreadyConfirmed && (await resolveUnsaved("abrir otro proyecto")) === "cancel") return;
  const project = useProject();
  const notices = useNotices();
  const ui = useUi();
  ui.busy = "Abriendo proyecto…";
  try {
    const report = await api.openProject(path);
    project.apply(report.snapshot);
    void useApp().refreshWelcome();

    if (report.recovery && (await offerRecovery(report.recovery))) return;
    if (report.relocated.length) {
      notices.push({
        level: "info",
        title: `${report.relocated.length} medio(s) reubicados automáticamente`,
        detail: "La carpeta del proyecto se había movido. Guarda para conservar las rutas nuevas.",
      });
    }
    if (report.missing.length) ui.missingDialog = { open: true, ids: report.missing };
  } catch (e) {
    if (e instanceof AstraError && e.code === "not_found") {
      const remove = await useDialogs().ask({
        title: "No se encuentra el proyecto",
        message: e.message,
        buttons: [
          { id: "keep", label: "Mantener en recientes" },
          { id: "remove", label: "Quitar de recientes", kind: "primary" },
        ],
        cancelId: "keep",
      });
      if (remove === "remove") await useApp().removeRecent(path);
    } else {
      notices.error(e, "No se pudo abrir el proyecto");
    }
  } finally {
    ui.busy = null;
  }
}

/** Pregunta si recuperar una copia más reciente que el archivo abierto. */
async function offerRecovery(info: RecoveryInfo): Promise<boolean> {
  const choice = await useDialogs().ask({
    title: "Hay cambios sin guardar de una sesión anterior",
    message: `Astra guardó una copia de «${info.projectName}» ${formatRelative(info.savedAt)}, más reciente que el archivo. ¿Quieres recuperarla?`,
    buttons: [
      { id: "ignore", label: "Abrir el archivo guardado" },
      { id: "recover", label: "Recuperar cambios", kind: "primary" },
    ],
    cancelId: "ignore",
  });
  if (choice !== "recover") {
    await api.discardRecovery(info.projectId);
    return false;
  }
  await recover(info);
  return true;
}

export async function recover(info: RecoveryInfo): Promise<void> {
  if ((await resolveUnsaved("recuperar otro proyecto")) === "cancel") return;
  const project = useProject();
  try {
    const report = await api.recoverProject(info.projectId);
    project.apply(report.snapshot);
    useNotices().push({
      level: "success",
      title: "Cambios recuperados",
      detail: info.originalPath ? "Guarda el proyecto para conservarlos." : "Este proyecto nunca se guardó: elige dónde guardarlo.",
    });
    if (report.missing.length) useUi().missingDialog = { open: true, ids: report.missing };
    void useApp().refreshWelcome();
  } catch (e) {
    useNotices().error(e, "No se pudo recuperar el proyecto");
  }
}

export async function discardRecovery(info: RecoveryInfo): Promise<void> {
  const choice = await useDialogs().ask({
    title: `¿Descartar los cambios de «${info.projectName}»?`,
    message: "La copia de recuperación se eliminará y no podrás volver a abrirla.",
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "discard", label: "Descartar", kind: "danger" },
    ],
    cancelId: "cancel",
  });
  if (choice !== "discard") return;
  await api.discardRecovery(info.projectId);
  await useApp().refreshWelcome();
}

export async function closeProject(): Promise<void> {
  const project = useProject();
  if (!project.isOpen) return;
  if ((await resolveUnsaved("cerrar el proyecto")) === "cancel") return;
  try {
    await api.closeProject(false);
  } catch {
    /* ya cerrado al descartar */
  }
  project.apply(null);
  await useApp().refreshWelcome();
}

/** Respuesta al botón de cerrar de la ventana con cambios sin guardar. */
export async function handleCloseRequested(): Promise<void> {
  if (useJobs().active.some((j) => j.kind === "export")) {
    const go = await useDialogs().ask({
      title: "Hay una exportación en marcha",
      message: "Si sales ahora se cancelará y tendrás que empezarla de nuevo.",
      buttons: [
        { id: "exit", label: "Cancelar la exportación y salir", kind: "danger" },
        { id: "stay", label: "Seguir exportando", kind: "primary" },
      ],
      cancelId: "stay",
    });
    if (go !== "exit") return;
  }
  const snap = useProject().snapshot;
  if (!snap?.dirty) return api.quitApp(false);
  const choice = await useDialogs().ask({
    title: `¿Guardar los cambios de «${snap?.project.name ?? "proyecto"}» antes de salir?`,
    message: "Si no los guardas, se perderán.",
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "discard", label: "Salir sin guardar" },
      { id: "save", label: "Guardar y salir", kind: "primary" },
    ],
    cancelId: "cancel",
  });
  if (choice === "cancel") return;
  if (choice === "save" && !(await saveProject())) return;
  await api.quitApp(choice === "discard");
}

export async function duplicateProject(): Promise<void> {
  const project = useProject();
  if (!project.snapshot) return;
  const path = await saveDialog({
    title: "Duplicar proyecto",
    defaultPath: `${project.snapshot.project.name} (copia).astra`,
    filters: PROJECT_FILTER,
  });
  if (!path) return;
  try {
    const created = await api.duplicateProject(path);
    useNotices().push({
      level: "success",
      title: "Copia del proyecto creada",
      detail: created,
      action: { label: "Abrir", run: () => void openProjectPath(created) },
    });
  } catch (e) {
    useNotices().error(e, "No se pudo duplicar el proyecto");
  }
}

// --- Medios -------------------------------------------------------------------

export async function importDialog(): Promise<void> {
  const selected = await openDialog({
    title: "Importar medios",
    multiple: true,
    directory: false,
    filters: [
      { name: "Todos los medios", extensions: [...VIDEO_EXTENSIONS, ...AUDIO_EXTENSIONS, ...IMAGE_EXTENSIONS] },
      { name: "Vídeo", extensions: VIDEO_EXTENSIONS },
      { name: "Audio", extensions: AUDIO_EXTENSIONS },
      { name: "Imágenes", extensions: IMAGE_EXTENSIONS },
      { name: "Todos los archivos", extensions: ["*"] },
    ],
  });
  if (!selected) return;
  await importPaths(Array.isArray(selected) ? selected : [selected]);
}

export async function importFolderDialog(): Promise<void> {
  const folder = await openDialog({ title: "Importar carpeta", directory: true, multiple: false });
  if (typeof folder === "string") await importPaths([folder]);
}

/** Importa en la carpeta que se está viendo (o en la raíz). */
export async function importPaths(paths: string[]): Promise<void> {
  const project = useProject();
  if (!project.isOpen || !paths.length) return;
  const scope = project.query.scope;
  const binId = scope.kind === "bin" ? scope.id : null;
  try {
    const jobId = await api.importMedia(paths, binId);
    // Los medios importados a una colección visible se añaden a ella al terminar.
    if (scope.kind === "collection") {
      const before = new Set(project.media.map((m) => m.id));
      void useJobs().whenFinished(jobId).then(() => {
        const added = project.media.filter((m) => !before.has(m.id)).map((m) => m.id);
        if (added.length) void project.addToCollection(scope.id, added);
      });
    }
  } catch (e) {
    useNotices().error(e, "No se pudo importar");
  }
}

export async function revealInFolder(path: string): Promise<void> {
  try {
    await revealItemInDir(path);
  } catch (e) {
    useNotices().error(e, "No se pudo mostrar en el Explorador");
  }
}

export async function relinkMedia(id: Uuid): Promise<void> {
  const project = useProject();
  const item = project.mediaById.get(id);
  if (!item) return;
  const path = await openDialog({ title: `Localizar «${item.name}»`, multiple: false, directory: false });
  if (typeof path !== "string") return;
  try {
    project.apply(await api.relinkMedia(id, path, false));
    useNotices().push({ level: "success", title: "Medio reubicado" }, 2500);
  } catch (e) {
    if (e instanceof AstraError && e.code === "fingerprint_mismatch") {
      const choice = await useDialogs().ask({
        title: "El archivo no parece el mismo",
        message: `El contenido del archivo elegido es distinto al de «${item.name}». Si lo usas, se volverá a analizar como un medio nuevo.`,
        buttons: [
          { id: "cancel", label: "Cancelar" },
          { id: "force", label: "Usar este archivo", kind: "primary" },
        ],
        cancelId: "cancel",
      });
      if (choice === "force") await project.run(() => api.relinkMedia(id, path, true), "No se pudo reubicar");
    } else {
      useNotices().error(e, "No se pudo reubicar");
    }
  }
}

export async function searchMissingDialog(): Promise<void> {
  const folder = await openDialog({ title: "Buscar los medios ausentes en…", directory: true, multiple: false });
  if (typeof folder !== "string") return;
  try {
    await api.searchMissing(folder);
  } catch (e) {
    useNotices().error(e, "No se pudo buscar");
  }
}

export async function generateProxy(id: Uuid): Promise<void> {
  try {
    await api.generateProxy(id);
  } catch (e) {
    useNotices().error(e, "No se pudo generar el proxy");
  }
}

export async function collectMedia(): Promise<void> {
  const project = useProject();
  if (!project.snapshot) return;
  if (!project.snapshot.path) {
    const choice = await useDialogs().ask({
      title: "Guarda el proyecto primero",
      message: "Los medios se copian en una carpeta junto al archivo del proyecto.",
      buttons: [
        { id: "cancel", label: "Cancelar" },
        { id: "save", label: "Guardar proyecto", kind: "primary" },
      ],
      cancelId: "cancel",
    });
    if (choice !== "save" || !(await saveProjectAs())) return;
  }
  const choice = await useDialogs().ask({
    title: "Recopilar medios",
    message: `Se copiarán ${project.media.length} archivo(s) a una carpeta junto al proyecto y el proyecto pasará a usar esas copias. Los originales no se mueven ni se borran.`,
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "collect", label: "Copiar medios", kind: "primary" },
    ],
    cancelId: "cancel",
  });
  if (choice !== "collect") return;
  try {
    await api.collectMedia(null);
  } catch (e) {
    useNotices().error(e, "No se pudieron recopilar los medios");
  }
}

// --- Subtítulos, capturas y herramientas automáticas -------------------------------

export async function importSubtitlesDialog(): Promise<void> {
  const file = await openDialog({ title: "Importar subtítulos", multiple: false, directory: false, filters: [{ name: "Subtítulos", extensions: ["srt", "vtt"] }] });
  if (typeof file !== "string") return;
  try {
    const r = await api.importSubtitles(file);
    useProject().apply(r.snapshot);
    useTimeline().monitor = "program";
    useNotices().push({ level: "success", title: `${r.outcome.selection.length} subtítulos importados`, detail: "Están en una pista nueva; edítalos como cualquier texto." });
  } catch (e) {
    useNotices().error(e, "No se pudieron importar los subtítulos");
  }
}

export async function exportSubtitlesDialog(): Promise<void> {
  const project = useProject();
  const name = project.project?.name ?? "Subtítulos";
  const path = await saveDialog({ title: "Exportar subtítulos", defaultPath: `${name}.srt`, filters: [{ name: "SubRip (SRT)", extensions: ["srt"] }] });
  if (!path) return;
  try {
    const r = await api.exportSubtitles(path);
    useNotices().push({ level: "success", title: `${r.count} subtítulos exportados`, detail: r.path, action: { label: "Mostrar en la carpeta", run: () => void revealInFolder(r.path) } });
  } catch (e) {
    useNotices().error(e, "No se pudieron exportar los subtítulos");
  }
}

/** Guarda el fotograma del cabezal como PNG y lo añade a la biblioteca. */
export async function captureFrameDialog(frame: number, label: string): Promise<void> {
  const project = useProject();
  const base = `${project.project?.name ?? "Captura"} ${label.replace(/:/g, "-")}`;
  const path = await saveDialog({ title: "Guardar captura del fotograma", defaultPath: `${base}.png`, filters: [{ name: "Imagen PNG", extensions: ["png"] }] });
  if (!path) return;
  try {
    const out = await api.captureFrame(frame, path);
    await importPaths([out]);
    useNotices().push({ level: "success", title: "Captura guardada", detail: "También se ha añadido a la biblioteca.", action: { label: "Mostrar en la carpeta", run: () => void revealInFolder(out) } });
  } catch (e) {
    useNotices().error(e, "No se pudo capturar el fotograma");
  }
}

async function runTool(start: () => Promise<Uuid>, title: string): Promise<void> {
  try {
    const id = await start();
    const done = await useJobs().whenFinished(id);
    if (done.state === "failed") useNotices().push({ level: "error", title, detail: done.error?.message ?? null });
  } catch (e) {
    useNotices().error(e, title);
  }
}

export const normalizeAudio = (clipIds: Uuid[], targetLufs: number) => runTool(() => api.normalizeAudio(clipIds, targetLufs), "No se pudo normalizar el volumen");
export const removeSilences = (clipId: Uuid, thresholdDb = -38, minSilence = 0.6) => runTool(() => api.removeSilences(clipId, thresholdDb, minSilence), "No se pudieron quitar los silencios");
export const duckUnderVoice = (clipId: Uuid, duckDb = -12) => runTool(() => api.duckUnderVoice(clipId, duckDb), "No se pudo bajar el volumen con la voz");
export const markBeats = (clipId: Uuid, every = 1) => runTool(() => api.markBeats(clipId, every), "No se pudo detectar el ritmo");
/** Pide un archivo `.cube` y lo añade a las LUT del proyecto. Devuelve su id. */
export async function importLut(): Promise<Uuid | null> {
  const path = await openDialog({ title: "Importar LUT", multiple: false, directory: false, filters: [{ name: "LUT 3D (.cube)", extensions: ["cube"] }] });
  if (typeof path !== "string") return null;
  try {
    const r = await api.importLut(path);
    useProject().apply(r.snapshot);
    return r.id;
  } catch (e) {
    useNotices().error(e, "No se pudo importar la LUT");
    return null;
  }
}

/** Pide el nuevo archivo de una LUT que se ha movido o perdido. */
export async function relinkLut(id: Uuid): Promise<void> {
  const path = await openDialog({ title: "Localizar LUT", multiple: false, directory: false, filters: [{ name: "LUT 3D (.cube)", extensions: ["cube"] }] });
  if (typeof path !== "string") return;
  try {
    useProject().apply(await api.relinkLut(id, path));
    forgetLut(id);
  } catch (e) {
    useNotices().error(e, "No se pudo usar ese archivo");
  }
}

/** Quita una LUT del proyecto (y de los clips que la usan). */
export async function removeLut(id: Uuid): Promise<void> {
  try {
    useProject().apply(await api.removeLut(id));
    forgetLut(id);
  } catch (e) {
    useNotices().error(e, "No se pudo quitar la LUT");
  }
}

export const reverseClip = (clipId: Uuid) => runTool(() => api.processClip(clipId, { kind: "reverse" }), "No se pudo invertir el clip");
export const denoiseClip = (clipId: Uuid, strength: DenoiseStrength = "medium") =>
  runTool(() => api.processClip(clipId, { kind: "denoise", strength }), "No se pudo reducir el ruido");
export const splitScenes = (clipId: Uuid, threshold = 0.3) => runTool(() => api.splitScenes(clipId, threshold), "No se pudieron detectar los planos");
