import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api } from "@/lib/api";
import { clipEnd, findClip, linkedIds, nextEditPoint, timelineDuration } from "@/lib/timeline";
import type { Frame, LookData, PasteClip, TimelineOp, Uuid } from "@/lib/types";
import { useNotices } from "./notices";
import { useProject } from "./project";

/** Estado de edición de la línea de tiempo (lo que no se guarda en el proyecto). */
export const useTimeline = defineStore("timeline", () => {
  const project = useProject();

  /** Píxeles por fotograma (zoom). */
  const zoom = ref(2);
  const playhead = ref<Frame>(0);
  const selection = ref<Uuid[]>([]);
  const snapping = ref(true);
  /** Rango de entrada/salida (I y O). */
  const inPoint = ref<Frame | null>(null);
  const outPoint = ref<Frame | null>(null);
  const clipboard = ref<PasteClip[]>([]);
  /** Qué muestra el monitor: un medio de la biblioteca o la línea de tiempo. */
  const monitor = ref<"source" | "program">("source");
  /** Contador para pedir al panel que encaje la línea de tiempo en el ancho visible. */
  const fitRequest = ref(0);
  /** Reproducción de la línea de tiempo en curso. */
  const playing = ref(false);
  const playRate = ref(1);
  const busy = ref(false);
  /** Aspecto provisional mientras se arrastra (en el monitor o un control), aún sin aplicar. */
  const lookPreview = ref<{ clipIds: Uuid[]; patch: LookData } | null>(null);
  /** Transición seleccionada en la línea de tiempo (se edita en el inspector). */
  const selectedTransition = ref<Uuid | null>(null);
  watch(selection, (s) => {
    if (s.length) selectedTransition.value = null;
  });

  /** Aplica de verdad un cambio de aspecto (un paso de deshacer) y quita la vista provisional. */
  async function updateLook(clipIds: Uuid[], patch: LookData, label?: string) {
    const ok = await edit({ op: "updateLook", clipIds, patch, label }, { select: false });
    lookPreview.value = null;
    return ok;
  }

  function previewLook(clipIds: Uuid[], patch: LookData) {
    lookPreview.value = { clipIds, patch };
  }

  const timeline = computed(() => project.project?.timeline ?? { tracks: [], markers: [] });
  const rate = computed(() => project.project?.settings.frameRate ?? { num: 30, den: 1 });
  const fps = computed(() => rate.value.num / rate.value.den);
  const duration = computed(() => timelineDuration(timeline.value));
  const selectedClips = computed(() => selection.value.map((id) => findClip(timeline.value, id)).filter((x) => !!x));

  // Selección y cabezal se limpian al cambiar de proyecto.
  watch(
    () => project.project?.id,
    () => {
      selection.value = [];
      playhead.value = 0;
      inPoint.value = outPoint.value = null;
      monitor.value = "source";
      playing.value = false;
    },
  );
  // Quita de la selección los clips que ya no existen (tras deshacer, por ejemplo).
  watch(timeline, (tl) => {
    if (selectedTransition.value && !tl.tracks.some((t) => t.transitions?.some((x) => x.id === selectedTransition.value))) selectedTransition.value = null;
    const kept = selection.value.filter((id) => !!findClip(tl, id));
    if (kept.length !== selection.value.length) selection.value = kept;
  });

  /** Aplica una operación en el núcleo. Devuelve `true` si salió bien. */
  async function edit(op: TimelineOp, opts: { select?: boolean; quiet?: boolean } = {}): Promise<boolean> {
    try {
      busy.value = true;
      const r = await api.timelineEdit(op);
      project.apply(r.snapshot);
      if (opts.select !== false && r.outcome.selection.length) selection.value = linkedIds(r.snapshot.project.timeline, r.outcome.selection);
      return true;
    } catch (e) {
      if (!opts.quiet) useNotices().error(e, "No se pudo editar la línea de tiempo");
      return false;
    } finally {
      busy.value = false;
    }
  }

  function seek(frame: Frame) {
    playhead.value = Math.max(0, Math.round(frame));
  }

  function select(id: Uuid, mode: "replace" | "toggle" | "add" = "replace") {
    const group = linkedIds(timeline.value, [id]);
    if (mode === "toggle") {
      const on = selection.value.includes(id);
      selection.value = on ? selection.value.filter((x) => !group.includes(x)) : [...new Set([...selection.value, ...group])];
    } else if (mode === "add") {
      selection.value = [...new Set([...selection.value, ...group])];
    } else {
      selection.value = group;
    }
  }

  function selectAll() {
    selection.value = timeline.value.tracks.flatMap((t) => t.clips.map((c) => c.id));
  }

  function clearSelection() {
    selection.value = [];
  }

  // --- Acciones de edición habituales ---

  /** Divide los clips seleccionados (o todos los de debajo del cabezal) en el cabezal. */
  const split = () => edit({ op: "split", frame: playhead.value, clipIds: selection.value.length ? selection.value : null });

  function remove(ripple = false): Promise<boolean> {
    if (selectedTransition.value) {
      const id = selectedTransition.value;
      selectedTransition.value = null;
      return edit({ op: "removeTransition", transitionId: id }, { select: false });
    }
    return selection.value.length ? edit({ op: "deleteClips", clipIds: selection.value, ripple }, { select: false }) : Promise.resolve(false);
  }

  function copy(cut = false) {
    const items = selectedClips.value;
    if (!items.length) return;
    const first = Math.min(...items.map((x) => x.clip.start));
    clipboard.value = items.map(({ track, clip }) => ({ trackId: track.id, trackKind: track.kind, offset: clip.start - first, clip: { ...clip } }));
    useNotices().push({ level: "info", title: cut ? "Clips cortados" : `${items.length} clip(s) copiados` }, 1800);
    if (cut) void remove(false);
  }

  const paste = () => (clipboard.value.length ? edit({ op: "pasteClips", clips: clipboard.value, at: playhead.value }) : Promise.resolve(false));
  const duplicate = () => (selection.value.length ? edit({ op: "duplicateClips", clipIds: selection.value }) : Promise.resolve(false));

  /**
   * Añade medios a la línea de tiempo: en el cabezal (insertando y desplazando
   * lo que haya detrás) o al final. Si el cabezal cae en mitad de un clip, se
   * inserta en su borde más cercano en lugar de partirlo por sorpresa.
   */
  async function addMedia(ids: Uuid[], where: "playhead" | "end"): Promise<boolean> {
    const items = ids.map((id) => project.mediaById.get(id)).filter((m) => !!m);
    if (!items.length) return false;
    monitor.value = "program";
    if (where === "end") {
      return edit({ op: "addClips", items: items.map((m) => ({ mediaId: m.id })), mode: "overwrite" });
    }
    const kind = items[0]!.kind === "audio" ? "audio" : "video";
    const track = timeline.value.tracks.find((t) => t.kind === kind && !t.locked);
    let at = playhead.value;
    const under = track?.clips.find((c) => at > c.start && at < clipEnd(c));
    if (under) at = at - under.start < clipEnd(under) - at ? under.start : clipEnd(under);
    const ok = await edit({ op: "addClips", items: items.map((m, i) => ({ mediaId: m.id, trackId: track?.id ?? null, start: i === 0 ? at : null })), mode: "insert" });
    if (ok) {
      const sel = selectedClips.value;
      if (sel.length) seek(Math.max(...sel.map((x) => clipEnd(x.clip))));
    }
    return ok;
  }

  function addMarker() {
    void edit({ op: "addMarker", frame: playhead.value }, { select: false });
  }

  function jumpEdit(dir: 1 | -1) {
    seek(nextEditPoint(timeline.value, playhead.value, dir));
  }

  /** Selecciona el clip bajo el cabezal en la pista superior (atajo práctico). */
  function clipUnderPlayhead(): Uuid | null {
    const tracks = [...timeline.value.tracks].reverse();
    for (const t of tracks) {
      const c = t.clips.find((c) => playhead.value >= c.start && playhead.value < clipEnd(c));
      if (c) return c.id;
    }
    return null;
  }

  function setIn() {
    inPoint.value = playhead.value;
    if (outPoint.value != null && outPoint.value <= playhead.value) outPoint.value = null;
  }

  function setOut() {
    outPoint.value = playhead.value;
    if (inPoint.value != null && inPoint.value >= playhead.value) inPoint.value = null;
  }

  function clearRange() {
    inPoint.value = outPoint.value = null;
  }

  return {
    zoom,
    playhead,
    selection,
    snapping,
    inPoint,
    outPoint,
    clipboard,
    monitor,
    fitRequest,
    playing,
    playRate,
    busy,
    lookPreview,
    selectedTransition,
    updateLook,
    previewLook,
    timeline,
    rate,
    fps,
    duration,
    selectedClips,
    edit,
    seek,
    select,
    selectAll,
    clearSelection,
    split,
    remove,
    copy,
    paste,
    duplicate,
    addMedia,
    addMarker,
    jumpEdit,
    clipUnderPlayhead,
    setIn,
    setOut,
    clearRange,
  };
});
