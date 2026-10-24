import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api } from "@/lib/api";
import { clipEnd, findClip, linkedIds, mediaIdOf, nextEditPoint, timelineDuration } from "@/lib/timeline";
import { evalKeys, keyAt, lookOf, mergeLook, staticPatch, upsertKey } from "@/lib/look";
import type { EqPreset, Frame, KeyProp, LookData, PasteClip, TimelineOp, Uuid } from "@/lib/types";
import { useNotices } from "./notices";
import { useProject } from "./project";

/** Efectos copiados de un clip. */
export interface CopiedEffects {
  /** El clip de origen estaba en una pista de audio (entonces solo se pega el sonido). */
  fromAudio: boolean;
  look: LookData;
  volume: number;
  eq: EqPreset;
  audioFadeIn: Frame;
  audioFadeOut: Frame;
}

/** Todas las propiedades del aspecto (para restablecerlas antes de pegar). */
const LOOK_KEYS: Array<keyof LookData> = ["lut", "crop", "blend", "chroma", "keyframes", "fit", "transform", "opacity", "fadeIn", "fadeOut", "color", "animIn", "animOut", "mask"];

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
  /** Efectos copiados de un clip (aspecto y sonido) para pegarlos en otros. */
  const copiedEffects = ref<CopiedEffects | null>(null);
  /** Qué muestra el monitor: un medio de la biblioteca o la línea de tiempo. */
  const monitor = ref<"source" | "program">("source");
  /** Contador para pedir al panel que encaje la línea de tiempo en el ancho visible. */
  const fitRequest = ref(0);
  /** Reproducción de la línea de tiempo en curso. */
  const playing = ref(false);
  const playRate = ref(1);
  const busy = ref(false);
  /** Aspecto provisional mientras se arrastra (en el monitor o un control), aún sin aplicar. */
  const lookPreview = ref<Record<Uuid, LookData> | null>(null);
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
    lookPreview.value = Object.fromEntries(clipIds.map((id) => [id, patch]));
  }

  // --- Propiedades animables (fotogramas clave) ---

  /** Fotograma del cabezal dentro del clip, o `null` si el cabezal está fuera. */
  function localFrame(clipId: Uuid): Frame | null {
    const c = findClip(timeline.value, clipId)?.clip;
    if (!c || playhead.value < c.start || playhead.value >= clipEnd(c)) return null;
    return playhead.value - c.start;
  }

  /** Parche que da a `prop` el valor `value` en el clip: si está animada, en el
   *  fotograma clave del cabezal (lo crea o lo actualiza); si no, el valor fijo. */
  function propPatch(clipId: Uuid, prop: KeyProp, value: number): LookData | null {
    const c = findClip(timeline.value, clipId)?.clip;
    if (!c) return null;
    const keys = lookOf(c.look).keyframes[prop];
    if (keys.length) {
      const local = Math.min(Math.max(0, playhead.value - c.start), c.duration - 1);
      return { keyframes: { [prop]: upsertKey(keys, local, value) } };
    }
    return prop === "volume" ? null : staticPatch(prop, value);
  }

  function propsPatch(clipId: Uuid, values: Partial<Record<KeyProp, number>>): LookData {
    let patch: LookData = {};
    for (const [prop, v] of Object.entries(values) as Array<[KeyProp, number]>) {
      const p = propPatch(clipId, prop, v);
      if (p) patch = mergeLook(patch, p);
    }
    return patch;
  }

  /** Vista provisional (mientras se arrastra) de unas propiedades en varios clips. */
  function previewProps(clipIds: Uuid[], values: Partial<Record<KeyProp, number>>) {
    lookPreview.value = Object.fromEntries(clipIds.map((id) => [id, propsPatch(id, values)]));
  }

  /** Aplica unas propiedades. Los clips que reciben el mismo parche van en una sola operación. */
  async function setProps(clipIds: Uuid[], values: Partial<Record<KeyProp, number>>, label: string) {
    const groups = new Map<string, { patch: LookData; ids: Uuid[] }>();
    for (const id of clipIds) {
      const patch = propsPatch(id, values);
      if (!Object.keys(patch).length) continue;
      const key = JSON.stringify(patch);
      const g = groups.get(key);
      if (g) g.ids.push(id);
      else groups.set(key, { patch, ids: [id] });
    }
    let ok = true;
    for (const g of groups.values()) ok = (await edit({ op: "updateLook", clipIds: g.ids, patch: g.patch, label }, { select: false })) && ok;
    lookPreview.value = null;
    return ok;
  }

  /** Activa/desactiva el fotograma clave de `prop` en el cabezal. `current` es el valor que se ve ahora. */
  async function toggleKey(clipId: Uuid, prop: KeyProp, current: number) {
    const c = findClip(timeline.value, clipId)?.clip;
    const local = localFrame(clipId);
    if (!c || local == null) return false;
    const keys = lookOf(c.look).keyframes[prop];
    if (keyAt(keys, local)) {
      const rest = keys.filter((k) => k.frame !== local);
      if (rest.length) return updateLook([clipId], { keyframes: { [prop]: rest } }, "Quitar fotograma clave");
      // Sin claves, la propiedad se queda fija en el valor que tenía en este punto.
      if (prop === "volume") {
        // Un solo paso de deshacer: volumen fijo y sin claves a la vez.
        const ok = await edit(
          {
            op: "batch",
            label: "Quitar animación",
            ops: [
              { op: "setClipProps", clipIds: [clipId], volume: current },
              { op: "updateLook", clipIds: [clipId], patch: { keyframes: { volume: [] } } },
            ],
          },
          { select: false },
        );
        lookPreview.value = null;
        return ok;
      }
      return updateLook([clipId], { keyframes: { [prop]: [] }, ...staticPatch(prop, current) }, "Quitar animación");
    }
    return updateLook([clipId], { keyframes: { [prop]: upsertKey(keys, local, current) } }, "Añadir fotograma clave");
  }

  /** Lleva el cabezal al fotograma clave anterior o siguiente del clip (de cualquier propiedad). */
  function jumpKey(clipId: Uuid, dir: -1 | 1) {
    const c = findClip(timeline.value, clipId)?.clip;
    if (!c) return;
    const frames = [...new Set(Object.values(lookOf(c.look).keyframes).flatMap((l) => l.map((k) => k.frame + c.start)))]
      .filter((f) => f >= c.start && f < clipEnd(c))
      .sort((a, b) => a - b);
    const target = dir > 0 ? frames.find((f) => f > playhead.value) : [...frames].reverse().find((f) => f < playhead.value);
    if (target != null) seek(target);
  }

  /** Valor del volumen del clip en el fotograma `f` de la línea de tiempo (con sus claves). */
  function volumeAt(clipId: Uuid, f: Frame): number {
    const c = findClip(timeline.value, clipId)?.clip;
    if (!c) return 1;
    return evalKeys(lookOf(c.look).keyframes.volume, f - c.start) ?? c.volume;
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

  // --- Copiar y pegar efectos (aspecto, animaciones, color y sonido) ---

  function copyEffects(clipId?: Uuid) {
    const found = findClip(timeline.value, clipId ?? selection.value[0] ?? "");
    if (!found) return;
    const { clip, track } = found;
    copiedEffects.value = {
      fromAudio: track.kind === "audio",
      look: structuredClone(clip.look ?? {}),
      volume: clip.volume,
      eq: clip.eq ?? "none",
      audioFadeIn: clip.audioFadeIn ?? 0,
      audioFadeOut: clip.audioFadeOut ?? 0,
    };
    useNotices().push({ level: "info", title: "Efectos copiados", detail: "Selecciona otros clips y usa «Pegar efectos» (Ctrl+Alt+V)." }, 2200);
  }

  /** Pega los efectos copiados en los clips seleccionados: el aspecto se sustituye
   *  entero en los clips de imagen y el volumen, la ecualización y los fundidos de
   *  sonido, en los que suenan. Todo en un paso de deshacer. */
  function pasteEffects(): Promise<boolean> {
    const src = copiedEffects.value;
    const items = selectedClips.value;
    if (!src || !items.length) return Promise.resolve(false);
    // De un clip de audio solo se pega el sonido (su aspecto está vacío y borraría el de destino).
    const visualItems = src.fromAudio ? [] : items.filter((x) => x.track.kind === "video");
    // Una LUT que ya no está en el proyecto (copiada de otro) no se pega.
    const known = new Set((project.project?.luts ?? []).map((l) => l.id));
    const look: LookData = { ...src.look };
    if (look.lut && !known.has(look.lut.id)) delete look.lut;
    // Lo propio de los medios (encuadre, croma, LUT) no va a textos ni fondos.
    const mediaOnly: LookData = { ...look };
    const generatedLook: LookData = { ...look };
    delete generatedLook.lut;
    delete generatedLook.chroma;
    delete generatedLook.fit;
    const mediaVisual = visualItems.filter((x) => x.clip.source.type === "media").map((x) => x.clip.id);
    const generated = visualItems.filter((x) => x.clip.source.type !== "media").map((x) => x.clip.id);
    const visual = visualItems.map((x) => x.clip.id);
    const audioTrack = items.filter((x) => x.track.kind === "audio").map((x) => x.clip.id);
    const sounding = items
      .filter(({ track, clip }) => (track.kind === "audio" || !clip.audioDetached) && !!project.mediaById.get(mediaIdOf(clip))?.info.audio)
      .map((x) => x.clip.id);
    const ops: TimelineOp[] = [];
    if (visual.length) {
      // Primero todo a su valor por defecto y después el aspecto copiado (si no, se mezclarían).
      ops.push({ op: "updateLook", clipIds: visual, patch: Object.fromEntries(LOOK_KEYS.map((k) => [k, null])) as LookData });
      if (mediaVisual.length) ops.push({ op: "updateLook", clipIds: mediaVisual, patch: mediaOnly });
      if (generated.length) ops.push({ op: "updateLook", clipIds: generated, patch: generatedLook });
    }
    if (audioTrack.length) ops.push({ op: "updateLook", clipIds: audioTrack, patch: { keyframes: { volume: src.look.keyframes?.volume ?? [] } } });
    if (sounding.length) ops.push({ op: "setClipProps", clipIds: sounding, volume: src.volume, eq: src.eq, audioFadeIn: src.audioFadeIn, audioFadeOut: src.audioFadeOut });
    if (!ops.length) return Promise.resolve(false);
    return edit({ op: "batch", ops, label: "Pegar efectos" }, { select: false });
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
    copiedEffects,
    copyEffects,
    pasteEffects,
    monitor,
    fitRequest,
    playing,
    playRate,
    busy,
    lookPreview,
    selectedTransition,
    updateLook,
    previewLook,
    localFrame,
    previewProps,
    setProps,
    toggleKey,
    jumpKey,
    volumeAt,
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
