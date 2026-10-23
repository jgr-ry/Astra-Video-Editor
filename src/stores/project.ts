import { defineStore } from "pinia";
import { computed, reactive, ref, shallowRef } from "vue";
import { api } from "@/lib/api";
import { filterMedia, rangeSelect, type LibraryQuery, type LibraryScope } from "@/lib/library";
import type { MediaItem, MediaRuntime, ProjectSnapshot, Uuid } from "@/lib/types";
import { useNotices } from "./notices";

/** Proyecto abierto: instantánea del núcleo, selección y vista de la biblioteca. */
export const useProject = defineStore("project", () => {
  const snapshot = shallowRef<ProjectSnapshot | null>(null);
  const selection = ref<Uuid[]>([]);
  const anchor = ref<Uuid | null>(null);
  /** Medio cargado en el monitor de previsualización. */
  const previewId = ref<Uuid | null>(null);
  /** Elemento en modo renombrar (biblioteca o árbol). */
  const renamingId = ref<Uuid | null>(null);

  const query = reactive<LibraryQuery>({
    scope: { kind: "all" },
    search: "",
    kind: "all",
    sort: "name",
    descending: false,
  });

  const project = computed(() => snapshot.value?.project ?? null);
  const isOpen = computed(() => snapshot.value != null);
  const media = computed(() => project.value?.media ?? []);
  const runtime = computed<Record<Uuid, MediaRuntime>>(() => snapshot.value?.mediaRuntime ?? {});
  const mediaById = computed(() => new Map(media.value.map((m) => [m.id, m])));
  const visibleMedia = computed(() =>
    project.value ? filterMedia(media.value, runtime.value, project.value.bins, project.value.collections, query) : [],
  );
  const selectedMedia = computed(() => selection.value.map((id) => mediaById.value.get(id)).filter((m): m is MediaItem => !!m));
  const previewMedia = computed(() => (previewId.value ? mediaById.value.get(previewId.value) ?? null : null));
  const missingCount = computed(() => media.value.filter((m) => runtime.value[m.id] && !runtime.value[m.id]!.online).length);

  /** Aplica una instantánea nueva y limpia referencias a elementos que ya no existen. */
  function apply(s: ProjectSnapshot | null) {
    if (s && snapshot.value && s.project.id === snapshot.value.project.id && s.revision < snapshot.value.revision) {
      return; // respuesta antigua que llega tarde
    }
    const projectChanged = s?.project.id !== snapshot.value?.project.id;
    snapshot.value = s;
    if (!s || projectChanged) {
      selection.value = [];
      anchor.value = null;
      previewId.value = null;
      query.scope = { kind: "all" };
      query.search = "";
      return;
    }
    const ids = new Set(s.project.media.map((m) => m.id));
    selection.value = selection.value.filter((id) => ids.has(id));
    if (previewId.value && !ids.has(previewId.value)) previewId.value = null;
    const sc = query.scope;
    if ((sc.kind === "bin" && sc.id && !s.project.bins.some((b) => b.id === sc.id)) ||
        (sc.kind === "collection" && !s.project.collections.some((c) => c.id === sc.id))) {
      query.scope = { kind: "all" };
    }
  }

  let refreshTimer: number | undefined;
  /** Los eventos del núcleo llegan en ráfagas: se agrupan antes de pedir la instantánea. */
  function scheduleRefresh(revision: number) {
    if (snapshot.value && revision !== 0 && revision <= snapshot.value.revision) return;
    window.clearTimeout(refreshTimer);
    refreshTimer = window.setTimeout(async () => {
      try {
        apply(await api.snapshot());
      } catch (e) {
        useNotices().error(e);
      }
    }, 80);
  }

  /** Ejecuta una acción que devuelve una instantánea, informando de los errores. */
  async function run(action: () => Promise<ProjectSnapshot>, errorTitle?: string): Promise<boolean> {
    try {
      apply(await action());
      return true;
    } catch (e) {
      useNotices().error(e, errorTitle);
      return false;
    }
  }

  // --- Selección ---
  function select(id: Uuid, mode: "replace" | "toggle" | "range" = "replace") {
    if (mode === "toggle") {
      selection.value = selection.value.includes(id) ? selection.value.filter((x) => x !== id) : [...selection.value, id];
      anchor.value = id;
    } else if (mode === "range") {
      selection.value = rangeSelect(visibleMedia.value, anchor.value, id);
    } else {
      selection.value = [id];
      anchor.value = id;
    }
  }

  function selectAll() {
    selection.value = visibleMedia.value.map((m) => m.id);
  }

  function clearSelection() {
    selection.value = [];
  }

  function setScope(scope: LibraryScope) {
    query.scope = scope;
    selection.value = [];
  }

  function preview(id: Uuid) {
    previewId.value = id;
  }

  // --- Acciones sobre el proyecto ---
  const undo = () => run(api.undo, "No se pudo deshacer");
  const redo = () => run(api.redo, "No se pudo rehacer");
  const rename = (name: string) => run(() => api.renameProject(name), "No se pudo renombrar el proyecto");

  const renameMedia = (id: Uuid, name: string) => run(() => api.renameMedia(id, name), "No se pudo renombrar");
  const setFavorite = (ids: Uuid[], favorite: boolean) => run(() => api.setFavorite(ids, favorite));
  const moveToBin = (ids: Uuid[], binId: Uuid | null) => run(() => api.moveMedia(ids, binId), "No se pudo mover");

  async function removeMedia(ids: Uuid[]) {
    const n = ids.length;
    if (await run(() => api.removeMedia(ids), "No se pudo quitar")) {
      useNotices().push({
        level: "info",
        title: n === 1 ? "Medio quitado del proyecto" : `${n} medios quitados del proyecto`,
        detail: "Los archivos originales no se han tocado.",
        action: { label: "Deshacer", run: () => void undo() },
      });
    }
  }

  async function createBin(name: string, parentId: Uuid | null): Promise<Uuid | null> {
    try {
      const r = await api.createBin(name, parentId);
      apply(r.snapshot);
      return r.id;
    } catch (e) {
      useNotices().error(e, "No se pudo crear la carpeta");
      return null;
    }
  }

  const renameBin = (id: Uuid, name: string) => run(() => api.renameBin(id, name), "No se pudo renombrar la carpeta");
  const moveBin = (id: Uuid, parentId: Uuid | null) => run(() => api.moveBin(id, parentId), "No se pudo mover la carpeta");
  const deleteBin = (id: Uuid) => run(() => api.deleteBin(id), "No se pudo eliminar la carpeta");

  async function createCollection(name: string, mediaIds: Uuid[]): Promise<Uuid | null> {
    try {
      const r = await api.createCollection(name, mediaIds);
      apply(r.snapshot);
      return r.id;
    } catch (e) {
      useNotices().error(e, "No se pudo crear la colección");
      return null;
    }
  }

  const renameCollection = (id: Uuid, name: string) => run(() => api.renameCollection(id, name));
  const deleteCollection = (id: Uuid) => run(() => api.deleteCollection(id));
  const addToCollection = (id: Uuid, mediaIds: Uuid[]) => run(() => api.addToCollection(id, mediaIds));
  const removeFromCollection = (id: Uuid, mediaIds: Uuid[]) => run(() => api.removeFromCollection(id, mediaIds));

  return {
    snapshot,
    selection,
    previewId,
    renamingId,
    query,
    project,
    isOpen,
    media,
    runtime,
    mediaById,
    visibleMedia,
    selectedMedia,
    previewMedia,
    missingCount,
    apply,
    scheduleRefresh,
    run,
    select,
    selectAll,
    clearSelection,
    setScope,
    preview,
    undo,
    redo,
    rename,
    renameMedia,
    setFavorite,
    moveToBin,
    removeMedia,
    createBin,
    renameBin,
    moveBin,
    deleteBin,
    createCollection,
    renameCollection,
    deleteCollection,
    addToCollection,
    removeFromCollection,
  };
});
