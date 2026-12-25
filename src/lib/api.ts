// Puente tipado con el núcleo en Rust. Toda llamada a `invoke` pasa por aquí.

import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ClipProcess,
  LutTable,
  AppSettings,
  CacheInfo,
  Capabilities,
  ErrorPayload,
  JobEvent,
  JobInfo,
  Notice,
  OpenReport,
  ProjectSettings,
  ProjectSnapshot,
  ProjectTemplate,
  RecentProject,
  RecoveryInfo,
  TimelineEditResult,
  TimelineOp,
  ExportCheck,
  TextPreview,
  TextSpec,
  ExportOption,
  ExportSettings,
  ExportStarted,
  Uuid,
} from "./types";
import type { UpdateAvailable, UpdateInfo, UpdateProgress } from "./updates";

/** Error devuelto por el núcleo, con un código estable y un mensaje para el usuario. */
export class AstraError extends Error {
  readonly code: string;
  constructor(payload: ErrorPayload) {
    super(payload.message);
    this.code = payload.code;
    this.name = "AstraError";
  }
}

function isPayload(e: unknown): e is ErrorPayload {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

/** Órdenes en marcha: la aplicación no debe reiniciarse mientras el núcleo trabaja. */
let running = 0;
export const runningCalls = () => running;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  running++;
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (isPayload(e)) throw new AstraError(e);
    throw new AstraError({ code: "internal", message: String(e) });
  } finally {
    running--;
  }
}

/** URL que la vista previa puede cargar para un archivo local autorizado. */
export const fileUrl = (path: string): string => convertFileSrc(path);

interface Created {
  id: Uuid;
  snapshot: ProjectSnapshot;
}

export const api = {
  // Aplicación
  appInfo: () => call<Capabilities>("app_info"),
  takeStartupFile: () => call<string | null>("take_startup_file"),
  getSettings: () => call<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) => call<AppSettings>("update_settings", { settings }),
  listTemplates: () => call<ProjectTemplate[]>("list_templates"),
  recentProjects: () => call<RecentProject[]>("recent_projects"),
  removeRecent: (path: string) => call<RecentProject[]>("remove_recent", { path }),
  cacheInfo: () => call<CacheInfo>("cache_info"),
  clearCache: () => call<CacheInfo>("clear_cache"),
  quitApp: (discard: boolean) => call<void>("quit_app", { discard }),
  updateInfo: () => call<UpdateInfo>("update_info"),
  updateCheck: () => call<UpdateAvailable | null>("update_check"),
  updateInstall: () => call<void>("update_install"),
  updateHold: (hold: boolean) => call<void>("update_hold", { hold }),

  // Proyecto
  snapshot: () => call<ProjectSnapshot | null>("project_snapshot"),
  newProject: (name: string, settings: ProjectSettings) => call<ProjectSnapshot>("new_project", { name, settings }),
  openProject: (path: string) => call<OpenReport>("open_project", { path }),
  saveProject: () => call<ProjectSnapshot>("save_project"),
  saveProjectAs: (path: string) => call<ProjectSnapshot>("save_project_as", { path }),
  duplicateProject: (path: string) => call<string>("duplicate_project", { path }),
  closeProject: (discard: boolean) => call<void>("close_project", { discard }),
  renameProject: (name: string) => call<ProjectSnapshot>("rename_project", { name }),
  updateProjectSettings: (settings: ProjectSettings) => call<ProjectSnapshot>("update_project_settings", { settings }),
  undo: () => call<ProjectSnapshot>("undo"),
  redo: () => call<ProjectSnapshot>("redo"),
  listRecoveries: () => call<RecoveryInfo[]>("list_recoveries"),
  recoverProject: (projectId: Uuid) => call<OpenReport>("recover_project", { projectId }),
  discardRecovery: (projectId: Uuid) => call<void>("discard_recovery", { projectId }),

  // Medios
  importMedia: (paths: string[], binId: Uuid | null) => call<Uuid>("import_media", { paths, binId }),
  listJobs: () => call<JobInfo[]>("list_jobs"),
  cancelJob: (id: Uuid) => call<boolean>("cancel_job", { id }),
  renameMedia: (id: Uuid, name: string) => call<ProjectSnapshot>("rename_media", { id, name }),
  setFavorite: (ids: Uuid[], favorite: boolean) => call<ProjectSnapshot>("set_favorite", { ids, favorite }),
  moveMedia: (ids: Uuid[], binId: Uuid | null) => call<ProjectSnapshot>("move_media", { ids, binId }),
  removeMedia: (ids: Uuid[]) => call<ProjectSnapshot>("remove_media", { ids }),
  generateProxy: (id: Uuid) => call<Uuid>("generate_proxy", { id }),
  waveform: (id: Uuid) => call<ArrayBuffer>("media_waveform", { id }),
  relinkMedia: (id: Uuid, path: string, force: boolean) => call<ProjectSnapshot>("relink_media", { id, path, force }),
  searchMissing: (folder: string) => call<Uuid>("search_missing", { folder }),
  collectMedia: (dest: string | null) => call<Uuid>("collect_media", { dest }),

  // Línea de tiempo
  timelineEdit: (op: TimelineOp) => call<TimelineEditResult>("timeline_edit", { op }),

  // Subtítulos y herramientas automáticas
  importSubtitles: (path: string) => call<TimelineEditResult>("import_subtitles", { path }),
  exportSubtitles: (path: string, trackId: Uuid | null = null) => call<{ path: string; count: number }>("export_subtitles", { path, trackId }),
  normalizeAudio: (clipIds: Uuid[], targetLufs: number) => call<Uuid>("normalize_audio", { clipIds, targetLufs }),
  removeSilences: (clipId: Uuid, thresholdDb: number, minSilence: number) => call<Uuid>("remove_silences", { clipId, thresholdDb, minSilence }),
  duckUnderVoice: (clipId: Uuid, duckDb: number) => call<Uuid>("duck_under_voice", { clipId, duckDb }),
  markBeats: (clipId: Uuid, every: number) => call<Uuid>("mark_beats", { clipId, every }),
  importLut: (path: string) => call<Created>("import_lut", { path }),
  lutTable: (id: Uuid) => call<LutTable>("lut_table", { id }),
  removeLut: (id: Uuid) => call<ProjectSnapshot>("remove_lut", { id }),
  relinkLut: (id: Uuid, path: string) => call<ProjectSnapshot>("relink_lut", { id, path }),
  processClip: (clipId: Uuid, process: ClipProcess) => call<Uuid>("process_clip", { clipId, process }),
  splitScenes: (clipId: Uuid, threshold: number) => call<Uuid>("split_scenes", { clipId, threshold }),
  captureFrame: (frame: number, path: string) => call<string>("capture_frame", { frame, path }),

  // Textos
  textPreview: (text: TextSpec, frameHeight: number) => call<TextPreview>("text_preview", { text, frameHeight }),

  // Exportación
  exportOptions: () => call<ExportOption[]>("export_options"),
  exportCheck: (settings: ExportSettings) => call<ExportCheck>("export_check", { settings }),
  startExport: (settings: ExportSettings) => call<ExportStarted>("start_export", { settings }),

  // Carpetas y colecciones
  createBin: (name: string, parentId: Uuid | null) => call<Created>("create_bin", { name, parentId }),
  renameBin: (id: Uuid, name: string) => call<ProjectSnapshot>("rename_bin", { id, name }),
  moveBin: (id: Uuid, parentId: Uuid | null) => call<ProjectSnapshot>("move_bin", { id, parentId }),
  deleteBin: (id: Uuid) => call<ProjectSnapshot>("delete_bin", { id }),
  createCollection: (name: string, mediaIds: Uuid[]) => call<Created>("create_collection", { name, mediaIds }),
  renameCollection: (id: Uuid, name: string) => call<ProjectSnapshot>("rename_collection", { id, name }),
  deleteCollection: (id: Uuid) => call<ProjectSnapshot>("delete_collection", { id }),
  addToCollection: (id: Uuid, mediaIds: Uuid[]) => call<ProjectSnapshot>("add_to_collection", { id, mediaIds }),
  removeFromCollection: (id: Uuid, mediaIds: Uuid[]) => call<ProjectSnapshot>("remove_from_collection", { id, mediaIds }),
};

export const events = {
  onJob: (cb: (e: JobEvent) => void): Promise<UnlistenFn> => listen<JobEvent>("astra://job", (e) => cb(e.payload)),
  onProjectChanged: (cb: (revision: number) => void): Promise<UnlistenFn> =>
    listen<{ revision: number }>("astra://project-changed", (e) => cb(e.payload.revision)),
  onNotice: (cb: (n: Notice) => void): Promise<UnlistenFn> => listen<Notice>("astra://notice", (e) => cb(e.payload)),
  onUpdateAvailable: (cb: (u: UpdateAvailable & { auto: boolean }) => void): Promise<UnlistenFn> =>
    listen<UpdateAvailable & { auto: boolean }>("astra://update-available", (e) => cb(e.payload)),
  onUpdateProgress: (cb: (p: UpdateProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateProgress>("astra://update-progress", (e) => cb(e.payload)),
  onCloseRequested: (cb: () => void): Promise<UnlistenFn> => listen("astra://close-requested", () => cb()),
};
