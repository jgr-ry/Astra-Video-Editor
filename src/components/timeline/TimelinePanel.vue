<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  Bookmark,
  Copy,
  Magnet,
  Plus,
  Scissors,
  SquareSplitHorizontal,
  Trash2,
  ZoomIn,
  ZoomOut,
  Maximize2,
} from "@lucide/vue";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { useUi, type MenuItem } from "@/stores/ui";
import { useDialogs } from "@/stores/dialogs";
import { combo, isTyping, modalOpen } from "@/lib/keys";
import { clipEnd, displayTracks, findClip, linkedIds, trackHeightPx, mediaIdOf } from "@/lib/timeline";
import type { Clip, MediaItem, Track, Transition, Uuid } from "@/lib/types";
import { TRANSITIONS, transitionLabel } from "@/lib/look";
import TimelineClip from "./TimelineClip.vue";
import TrackHeader from "./TrackHeader.vue";
import TimelineRuler from "./TimelineRuler.vue";
import Timecode from "@/components/preview/Timecode.vue";
import { HEADER_W, RULER_H, useTimelineInteractions, type Row } from "./useTimelineInteractions";
import { registerDropZone } from "@/components/library/useMediaDrag";
import * as flows from "@/lib/workflows";

const tl = useTimeline();
const project = useProject();
const ui = useUi();
const dialogs = useDialogs();

const scroller = ref<HTMLElement | null>(null);
const scroll = ref({ left: 0, top: 0, width: 800, height: 300 });

const MIN_ZOOM = 0.02;
const MAX_ZOOM = 48;

const media = computed(() => project.mediaById as Map<Uuid, MediaItem>);

const rows = computed<Row[]>(() => {
  let top = 0;
  const kindCount = { video: 0, audio: 0 };
  const list = displayTracks(tl.timeline);
  const videoTotal = list.filter((t) => t.kind === "video").length;
  return list.map((track) => {
    const height = trackHeightPx(track.height, track.kind);
    // V1 es kindIndex 0 aunque se dibuje abajo del bloque de vídeo.
    const kindIndex = track.kind === "video" ? videoTotal - 1 - kindCount.video++ : kindCount.audio++;
    const row = { track, top, height, kindIndex };
    top += height;
    return row;
  });
});
const rowsHeight = computed(() => rows.value.reduce((s, r) => s + r.height, 0));
const firstAudioTop = computed(() => rows.value.find((r) => r.track.kind === "audio")?.top ?? null);

const contentFrames = computed(() => Math.max(tl.duration + Math.round(tl.fps * 30), Math.ceil(scroll.value.width / tl.zoom)));
const contentWidth = computed(() => contentFrames.value * tl.zoom);

/** Fotogramas visibles (con margen) para dibujar solo lo necesario. */
const view = computed<[number, number]>(() => {
  const margin = 200 / tl.zoom;
  return [scroll.value.left / tl.zoom - margin, (scroll.value.left + scroll.value.width) / tl.zoom + margin];
});

const ix = useTimelineInteractions({ scroller, rows, media });
const dragging = computed(() => ix.drag.s.kind !== "none");

function visibleClips(track: Track): Clip[] {
  const [a, b] = view.value;
  return track.clips.filter((c) => clipEnd(c) >= a && c.start <= b);
}

function shown(clip: Clip): Clip {
  if (!dragging.value) return clip;
  const d = ix.displayed(clip);
  return d.start === clip.start && d.duration === clip.duration && d.sourceInUs === clip.sourceInUs && (d.speed ?? clip.speed) === clip.speed ? clip : { ...clip, ...d };
}

const movingIds = computed(() => (ix.drag.s.kind === "move" && ix.drag.s.started ? new Set(ix.drag.s.ids) : new Set<Uuid>()));
const selectedSet = computed(() => new Set(tl.selection));

// --- Desplazamiento y zoom ---

let scrollRaf = 0;
function onScroll() {
  cancelAnimationFrame(scrollRaf);
  scrollRaf = requestAnimationFrame(() => {
    const el = scroller.value;
    if (!el) return;
    scroll.value = { left: el.scrollLeft, top: el.scrollTop, width: el.clientWidth - HEADER_W, height: el.clientHeight };
  });
}

function setZoom(z: number, anchorClientX?: number) {
  const el = scroller.value;
  const next = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));
  if (!el) {
    tl.zoom = next;
    return;
  }
  // Mantiene fijo el fotograma bajo el puntero (o bajo el cabezal).
  const r = el.getBoundingClientRect();
  const anchorX = anchorClientX != null ? anchorClientX - r.left - HEADER_W : tl.playhead * tl.zoom - el.scrollLeft;
  const frame = (el.scrollLeft + anchorX) / tl.zoom;
  tl.zoom = next;
  void nextTick(() => {
    el.scrollLeft = Math.max(0, frame * next - anchorX);
    onScroll();
  });
}

function onWheel(e: WheelEvent) {
  if (e.ctrlKey || e.metaKey) {
    e.preventDefault();
    setZoom(tl.zoom * Math.exp(-e.deltaY * 0.0025), e.clientX);
  } else if (e.shiftKey && scroller.value) {
    e.preventDefault();
    scroller.value.scrollLeft += e.deltaY;
  }
}

function fit() {
  const width = Math.max(200, scroll.value.width - 40);
  const frames = Math.max(tl.duration, Math.round(tl.fps * 10));
  setZoom(width / frames);
  void nextTick(() => scroller.value?.scrollTo({ left: 0 }));
}

// Control de zoom logarítmico (0–100).
const zoomSlider = computed({
  get: () => (Math.log(tl.zoom / MIN_ZOOM) / Math.log(MAX_ZOOM / MIN_ZOOM)) * 100,
  set: (v: number) => setZoom(MIN_ZOOM * Math.pow(MAX_ZOOM / MIN_ZOOM, v / 100)),
});

watch(() => tl.fitRequest, fit);

// El cabezal se mantiene visible durante la reproducción (paso de página).
watch(
  () => tl.playhead,
  (f) => {
    const el = scroller.value;
    if (!el || dragging.value) return;
    const x = f * tl.zoom;
    const w = el.clientWidth - HEADER_W;
    if (x < el.scrollLeft || x > el.scrollLeft + w - 20) el.scrollLeft = Math.max(0, x - w * 0.1);
  },
);

// --- Acciones ---

const canSplit = computed(() => tl.timeline.tracks.some((t) => !t.locked && t.clips.some((c) => tl.playhead > c.start && tl.playhead < clipEnd(c))));
const hasSelection = computed(() => tl.selection.length > 0);
const canSeparate = computed(() =>
  tl.selectedClips.some(({ track, clip }) => track.kind === "video" && !clip.audioDetached && media.value.get(mediaIdOf(clip))?.info.audio && media.value.get(mediaIdOf(clip))?.kind === "video"),
);

function addTrack(kind: "video" | "audio") {
  void tl.edit({ op: "addTrack", kind }, { select: false });
}

async function removeTrack(track: Track) {
  if (track.clips.length) {
    const ok = await dialogs.ask({
      title: `¿Eliminar la pista «${track.name}»?`,
      message: `Se quitarán sus ${track.clips.length} clip(s) de la línea de tiempo. Puedes deshacerlo con Ctrl+Z.`,
      buttons: [
        { id: "cancel", label: "Cancelar" },
        { id: "delete", label: "Eliminar pista", kind: "danger" },
      ],
      cancelId: "cancel",
    });
    if (ok !== "delete") return;
  }
  void tl.edit({ op: "removeTrack", trackId: track.id }, { select: false });
}

function updateTrack(track: Track, patch: { name?: string; locked?: boolean; hidden?: boolean; muted?: boolean; solo?: boolean }) {
  void tl.edit({ op: "updateTrack", trackId: track.id, ...patch }, { select: false });
}

function trackMenu(e: MouseEvent, track: Track) {
  const sameKind = tl.timeline.tracks.filter((t) => t.kind === track.kind);
  const index = sameKind.findIndex((t) => t.id === track.id);
  ui.openContextMenu(e, [
    { id: "add-v", label: "Añadir pista de vídeo", run: () => addTrack("video") },
    { id: "add-a", label: "Añadir pista de audio", run: () => addTrack("audio") },
    {
      id: "height",
      label: "Altura",
      separatorBefore: true,
      children: (["small", "medium", "large"] as const).map((h) => ({
        id: h,
        label: h === "small" ? "Pequeña" : h === "medium" ? "Mediana" : "Grande",
        checked: track.height === h,
        run: () => void tl.edit({ op: "updateTrack", trackId: track.id, height: h }, { select: false }),
      })),
    },
    {
      id: "up",
      label: track.kind === "video" ? "Subir pista" : "Subir pista",
      disabled: track.kind === "video" ? index === sameKind.length - 1 : index === 0,
      run: () => void tl.edit({ op: "moveTrack", trackId: track.id, index: track.kind === "video" ? index + 1 : index - 1 }, { select: false }),
    },
    {
      id: "down",
      label: "Bajar pista",
      disabled: track.kind === "video" ? index === 0 : index === sameKind.length - 1,
      run: () => void tl.edit({ op: "moveTrack", trackId: track.id, index: track.kind === "video" ? index - 1 : index + 1 }, { select: false }),
    },
    {
      id: "volume",
      label: "Volumen de la pista",
      separatorBefore: true,
      children: [6, 3, 0, -3, -6, -12, -20].map((db) => {
        const gain = Math.pow(10, db / 20);
        return {
          id: `db${db}`,
          label: db === 0 ? "0 dB (original)" : `${db > 0 ? "+" : "−"}${Math.abs(db)} dB`,
          checked: Math.abs((track.volume ?? 1) - gain) < 0.01,
          run: () => void tl.edit({ op: "updateTrack", trackId: track.id, volume: db === 0 ? 1 : gain }, { select: false }),
        };
      }),
    },
    { id: "solo", label: track.solo ? "Quitar el solo" : "Solo (escuchar solo esta pista)", checked: !!track.solo, run: () => void tl.edit({ op: "updateTrack", trackId: track.id, solo: !track.solo }, { select: false }) },
    { id: "remove", label: "Eliminar pista", danger: true, separatorBefore: true, disabled: track.locked, run: () => void removeTrack(track) },
  ]);
}

function clipMenu(e: MouseEvent, clip: Clip) {
  if (!tl.selection.includes(clip.id)) tl.select(clip.id);
  const sel = tl.selectedClips;
  const ids = tl.selection;
  const single = sel.length === 1 || linkedIds(tl.timeline, [clip.id]).length === sel.length ? clip : null;
  const m = media.value.get(mediaIdOf(clip));
  const allEnabled = sel.every((x) => x.clip.enabled);
  const allMuted = sel.every((x) => x.clip.muted);
  const linked = sel.some((x) => x.clip.linkId);
  // Fundido cruzado con el clip que va justo detrás (pistas de audio).
  const track = tl.timeline.tracks.find((t) => t.clips.some((c) => c.id === clip.id));
  const next = track?.kind === "audio" ? track.clips.find((c) => c.start === clipEnd(clip)) : undefined;
  const items: MenuItem[] = [
    { id: "split", label: "Dividir en el cabezal", shortcut: "Ctrl+B", disabled: !sel.some((x) => tl.playhead > x.clip.start && tl.playhead < clipEnd(x.clip)), run: () => void tl.split() },
    { id: "cut", label: "Cortar", shortcut: "Ctrl+X", separatorBefore: true, run: () => tl.copy(true) },
    { id: "copy", label: "Copiar", shortcut: "Ctrl+C", run: () => tl.copy() },
    { id: "paste", label: "Pegar en el cabezal", shortcut: "Ctrl+V", disabled: !tl.clipboard.length, run: () => void tl.paste() },
    { id: "dup", label: "Duplicar", shortcut: "Ctrl+D", run: () => void tl.duplicate() },
    { id: "copy-fx", label: "Copiar efectos", shortcut: "Ctrl+Alt+C", separatorBefore: true, run: () => tl.copyEffects(clip.id) },
    { id: "paste-fx", label: "Pegar efectos", shortcut: "Ctrl+Alt+V", disabled: !tl.copiedEffects, run: () => void tl.pasteEffects() },
    { id: "sep", label: "Separar audio", separatorBefore: true, disabled: !canSeparate.value, run: () => void tl.edit({ op: "separateAudio", clipIds: ids }) },
    linked
      ? { id: "unlink", label: "Desvincular audio y vídeo", run: () => void tl.edit({ op: "unlink", clipIds: ids }, { select: false }) }
      : { id: "link", label: "Vincular clips", disabled: ids.length < 2, run: () => void tl.edit({ op: "link", clipIds: ids }) },
    {
      id: "restore",
      label: "Recuperar el audio original",
      disabled: !(single && clip.audioDetached && !clip.linkId),
      run: () => void tl.edit({ op: "setClipProps", clipIds: [clip.id], audioDetached: false }),
    },
    {
      id: "xfade",
      label: "Fundido cruzado con el siguiente",
      disabled: !next || !!track?.locked,
      run: () => {
        if (!next) return;
        const frames = Math.max(2, Math.min(Math.round(tl.fps), 2 * Math.min(clip.duration, next.duration)));
        void tl.edit({ op: "addTransition", leftClipId: clip.id, rightClipId: next.id, kind: "dissolve", frames }, { select: false });
      },
    },
    { id: "mute", label: allMuted ? "Activar sonido" : "Silenciar", run: () => void tl.edit({ op: "setClipProps", clipIds: ids, muted: !allMuted }) },
    {
      id: "freeze",
      label: "Congelar fotograma",
      separatorBefore: true,
      disabled: !(m?.kind === "video" && !clip.freeze && tl.playhead >= clip.start && tl.playhead < clipEnd(clip)),
      run: () => void tl.edit({ op: "freezeFrame", clipId: clip.id, frame: tl.playhead, duration: Math.round(2 * tl.fps) }),
    },
    { id: "scenes", label: "Dividir por cambios de plano", disabled: m?.kind !== "video" || !!clip.freeze, run: () => void flows.splitScenes(clip.id) },
    { id: "silence", label: "Quitar silencios", disabled: !m?.info.audio || !!clip.freeze, run: () => void flows.removeSilences(clip.id) },
    { id: "beats", label: "Marcar el ritmo", disabled: !m?.info.audio || !!clip.freeze, run: () => void flows.markBeats(clip.id) },
    { id: "normalize", label: "Normalizar volumen", disabled: !m?.info.audio, run: () => void flows.normalizeAudio(ids, -16) },
    {
      id: "denoise",
      label: "Reducir ruido",
      disabled: !single || !m?.info.audio || !!clip.freeze,
      children: [
        { id: "light", label: "Suave", run: () => void flows.denoiseClip(clip.id, "light") },
        { id: "medium", label: "Media", run: () => void flows.denoiseClip(clip.id, "medium") },
        { id: "strong", label: "Fuerte", run: () => void flows.denoiseClip(clip.id, "strong") },
      ],
    },
    { id: "reverse", label: "Invertir clip", disabled: !single || !m || m.kind === "image" || !!clip.freeze, run: () => void flows.reverseClip(clip.id) },
    { id: "enable", label: allEnabled ? "Desactivar clip" : "Activar clip", run: () => void tl.edit({ op: "setClipProps", clipIds: ids, enabled: !allEnabled }) },
    { id: "reveal", label: "Mostrar en la biblioteca", separatorBefore: true, disabled: !m, run: () => m && revealInLibrary(m.id) },
    { id: "del", label: "Eliminar", shortcut: "Supr", danger: true, separatorBefore: true, run: () => void tl.remove(false) },
    { id: "ripple", label: "Eliminar y cerrar hueco", shortcut: "Mayús+Supr", danger: true, run: () => void tl.remove(true) },
  ];
  ui.openContextMenu(e, items);
}

function laneMenu(e: MouseEvent, track: Track) {
  const frame = Math.max(0, Math.round(ix.frameAtClient(e.clientX)));
  const inGap = !track.clips.some((c) => frame >= c.start && frame < clipEnd(c)) && track.clips.some((c) => c.start > frame);
  ui.openContextMenu(e, [
    {
      id: "paste",
      label: "Pegar aquí",
      disabled: !tl.clipboard.length,
      run: () => void tl.edit({ op: "pasteClips", clips: tl.clipboard, at: frame }),
    },
    { id: "gap", label: "Cerrar hueco", disabled: !inGap || track.locked, run: () => void tl.edit({ op: "closeGap", trackId: track.id, frame }, { select: false }) },
    { id: "marker", label: "Añadir marcador aquí", separatorBefore: true, run: () => void tl.edit({ op: "addMarker", frame }, { select: false }) },
    { id: "add-v", label: "Añadir pista de vídeo", separatorBefore: true, run: () => addTrack("video") },
    { id: "add-a", label: "Añadir pista de audio", run: () => addTrack("audio") },
  ]);
}

function markerMenu(e: MouseEvent, id: Uuid) {
  const m = tl.timeline.markers.find((x) => x.id === id);
  if (!m) return;
  const colors: Array<[string, string]> = [
    ["#f2b53d", "Ámbar"],
    ["#ff6464", "Rojo"],
    ["#3fbf8f", "Verde"],
    ["#5b8cff", "Azul"],
    ["#b07cff", "Violeta"],
  ];
  ui.openContextMenu(e, [
    { id: "go", label: "Ir al marcador", run: () => tl.seek(m.frame) },
    {
      id: "color",
      label: "Color",
      children: colors.map(([c, name]) => ({ id: c, label: name, checked: m.color === c, run: () => void tl.edit({ op: "updateMarker", markerId: id, color: c }, { select: false }) })),
    },
    { id: "del", label: "Eliminar marcador", danger: true, separatorBefore: true, run: () => void tl.edit({ op: "removeMarker", markerId: id }, { select: false }) },
  ]);
}

// --- Transiciones ---

function transitionStyle(track: Track, tr: Transition) {
  const left = track.clips.find((c) => c.id === tr.left);
  if (!left) return { display: "none" };
  const cut = clipEnd(left);
  const before = Math.floor(tr.frames / 2);
  const w = Math.max(14, tr.frames * tl.zoom);
  return { left: `${(cut - before) * tl.zoom + (tr.frames * tl.zoom - w) / 2}px`, width: `${w}px` };
}

function selectTransition(id: Uuid) {
  tl.clearSelection();
  tl.selectedTransition = id;
}

function transitionMenu(e: MouseEvent, id: Uuid) {
  selectTransition(id);
  ui.openContextMenu(e, [
    {
      id: "kind",
      label: "Tipo",
      children: TRANSITIONS.map((t) => ({ id: t.kind, label: t.label, run: () => void tl.edit({ op: "updateTransition", transitionId: id, kind: t.kind }, { select: false }) })),
    },
    { id: "del", label: "Quitar transición", shortcut: "Supr", danger: true, separatorBefore: true, run: () => void tl.edit({ op: "removeTransition", transitionId: id }, { select: false }) },
  ]);
}

function revealInLibrary(mediaId: Uuid) {
  project.setScope({ kind: "all" });
  project.select(mediaId);
  project.preview(mediaId);
  tl.monitor = "source";
}

// --- Teclado ---

function onKey(e: KeyboardEvent) {
  if (isTyping(e) || modalOpen() || ui.contextMenu) return;
  const k = combo(e);
  const step = (n: number) => tl.seek(tl.playhead + n);
  const map: Record<string, (() => void) | undefined> = {
    "Ctrl+B": () => void tl.split(),
    S: () => void tl.split(),
    Delete: () => void tl.remove(false),
    Backspace: () => void tl.remove(false),
    "Shift+Delete": () => void tl.remove(true),
    "Shift+Backspace": () => void tl.remove(true),
    "Ctrl+C": () => tl.copy(),
    "Ctrl+X": () => tl.copy(true),
    "Ctrl+V": () => void tl.paste(),
    "Ctrl+Alt+C": () => tl.copyEffects(),
    "Ctrl+Alt+V": () => void tl.pasteEffects(),
    "Ctrl+D": () => void tl.duplicate(),
    "Ctrl+A": () => tl.selectAll(),
    Escape: () => {
      tl.clearSelection();
      tl.selectedTransition = null;
    },
    ArrowLeft: () => step(-1),
    ArrowRight: () => step(1),
    "Shift+ArrowLeft": () => step(-Math.round(tl.fps)),
    "Shift+ArrowRight": () => step(Math.round(tl.fps)),
    ArrowUp: () => tl.jumpEdit(-1),
    ArrowDown: () => tl.jumpEdit(1),
    Home: () => tl.seek(0),
    End: () => tl.seek(tl.duration),
    M: () => tl.addMarker(),
    I: () => tl.setIn(),
    O: () => tl.setOut(),
    "Ctrl+Shift+X": () => tl.clearRange(),
    "+": () => setZoom(tl.zoom * 1.4),
    "=": () => setZoom(tl.zoom * 1.4),
    "-": () => setZoom(tl.zoom / 1.4),
    "Shift+Z": fit,
    N: () => (tl.snapping = !tl.snapping),
  };
  const fn = map[k];
  if (fn) {
    e.preventDefault();
    e.stopPropagation();
    fn();
  }
}

// --- Ciclo de vida ---

let resizeObs: ResizeObserver | undefined;
let unregister: (() => void) | undefined;

onMounted(() => {
  onScroll();
  resizeObs = new ResizeObserver(onScroll);
  if (scroller.value) resizeObs.observe(scroller.value);
  unregister = registerDropZone({
    hover: ix.dropHover,
    drop: () => void ix.dropCommit(),
    leave: ix.dropLeave,
  });
  // Al abrir un proyecto con clips, encaja la secuencia en el ancho visible.
  if (tl.duration > 0) void nextTick(fit);
});

onBeforeUnmount(() => {
  resizeObs?.disconnect();
  unregister?.();
});

watch(
  () => project.project?.id,
  () => void nextTick(() => (tl.duration > 0 ? fit() : setZoom(2))),
);

const marquee = computed(() => {
  const s = ix.drag.s;
  if (s.kind !== "marquee" || !s.started) return null;
  return { left: Math.min(s.x0, s.x1), top: Math.min(s.y0, s.y1), width: Math.abs(s.x1 - s.x0), height: Math.abs(s.y1 - s.y0) };
});

const slipInfo = computed(() => {
  const s = ix.drag.s;
  if (s.kind !== "slip") return null;
  const c = findClip(tl.timeline, s.clipId)?.clip;
  return c ? { left: c.start * tl.zoom, seconds: (c.sourceInUs + s.deltaUs) / 1e6 } : null;
});

const isEmpty = computed(() => tl.timeline.tracks.every((t) => t.clips.length === 0));
</script>

<template>
  <section class="timeline" tabindex="-1" aria-label="Línea de tiempo" @keydown="onKey" @pointerdown="tl.monitor = 'program'">
    <header class="toolbar">
      <div class="group">
        <button type="button" class="tool" :disabled="!canSplit" title="Dividir en el cabezal (Ctrl+B)" @click="tl.split()">
          <Scissors /><span>Dividir</span>
        </button>
        <button type="button" class="tool" :disabled="!hasSelection" title="Eliminar (Supr). Mayús+Supr cierra el hueco" @click="tl.remove(false)">
          <Trash2 /><span>Eliminar</span>
        </button>
        <button type="button" class="tool" :disabled="!hasSelection" title="Duplicar (Ctrl+D)" @click="tl.duplicate()">
          <Copy /><span>Duplicar</span>
        </button>
        <button type="button" class="tool" :disabled="!canSeparate" title="Separar el audio del vídeo en su propia pista" @click="tl.edit({ op: 'separateAudio', clipIds: tl.selection })">
          <SquareSplitHorizontal /><span>Separar audio</span>
        </button>
        <button type="button" class="tool icon" title="Añadir marcador (M)" aria-label="Añadir marcador" @click="tl.addMarker()">
          <Bookmark />
        </button>
      </div>

      <div class="center">
        <Timecode :seconds="tl.playhead / tl.fps" :rate="tl.rate" class="tc" label="Posición del cabezal" />
        <span class="faint num total">/ {{ Math.floor(tl.duration / tl.fps / 60) }}:{{ String(Math.floor((tl.duration / tl.fps) % 60)).padStart(2, "0") }}</span>
      </div>

      <div class="group right">
        <button
          type="button"
          class="icon-btn"
          :aria-pressed="tl.snapping"
          :title="tl.snapping ? 'Imán activado (N). Mantén Alt para moverte libremente' : 'Imán desactivado (N)'"
          aria-label="Imán"
          @click="tl.snapping = !tl.snapping"
        >
          <Magnet />
        </button>
        <span class="divider" />
        <button type="button" class="icon-btn" title="Alejar (-)" aria-label="Alejar" @click="setZoom(tl.zoom / 1.4)"><ZoomOut /></button>
        <input v-model.number="zoomSlider" type="range" min="0" max="100" step="0.5" class="zoom" aria-label="Zoom de la línea de tiempo" title="Zoom (Ctrl + rueda)" />
        <button type="button" class="icon-btn" title="Acercar (+)" aria-label="Acercar" @click="setZoom(tl.zoom * 1.4)"><ZoomIn /></button>
        <button type="button" class="icon-btn" title="Encajar la secuencia (Mayús+Z)" aria-label="Encajar" @click="fit"><Maximize2 /></button>
        <span class="divider" />
        <button type="button" class="tool" title="Añadir pista" @click="ui.openContextMenu($event, [
          { id: 'v', label: 'Pista de vídeo', run: () => addTrack('video') },
          { id: 'a', label: 'Pista de audio', run: () => addTrack('audio') },
        ])">
          <Plus /><span>Pista</span>
        </button>
      </div>
    </header>

    <div ref="scroller" class="scroller" :class="{ dragging }" @scroll="onScroll" @wheel="onWheel">
      <div class="canvas" :style="{ width: `${HEADER_W + contentWidth}px`, height: `${RULER_H + rowsHeight}px` }">
        <!-- Regla -->
        <div class="ruler-row" :style="{ height: `${RULER_H}px` }">
          <div class="corner" :style="{ width: `${HEADER_W}px` }" />
          <div class="ruler" :style="{ width: `${contentWidth}px` }" @pointerdown="ix.startScrub">
            <div class="ruler-canvas" :style="{ left: `${scroll.left}px` }">
              <TimelineRuler :zoom="tl.zoom" :scroll-left="scroll.left" :width="scroll.width" :rate="tl.rate" />
            </div>
            <div
              v-if="tl.inPoint != null || tl.outPoint != null"
              class="range"
              :style="{ left: `${(tl.inPoint ?? 0) * tl.zoom}px`, width: `${((tl.outPoint ?? tl.duration) - (tl.inPoint ?? 0)) * tl.zoom}px` }"
            />
            <button
              v-for="m in tl.timeline.markers"
              :key="m.id"
              type="button"
              class="marker"
              :style="{ left: `${m.frame * tl.zoom}px`, '--mc': m.color }"
              :title="m.name || 'Marcador'"
              @pointerdown.stop
              @click.stop="tl.seek(m.frame)"
              @contextmenu.stop="markerMenu($event, m.id)"
            />
            <div class="playhead-head" :style="{ left: `${tl.playhead * tl.zoom}px` }" />
          </div>
        </div>

        <!-- Pistas -->
        <div
          v-for="row in rows"
          :key="row.track.id"
          class="row"
          :class="[row.track.kind, { first: row.top === firstAudioTop }]"
          :style="{ height: `${row.height}px` }"
        >
          <TrackHeader
            class="track-header"
            :track="row.track"
            :height="row.height"
            :style="{ width: `${HEADER_W}px` }"
            @update="(p) => updateTrack(row.track, p)"
            @menu="(e) => trackMenu(e, row.track)"
          />
          <div
            class="lane"
            :class="{ locked: row.track.locked, hidden: row.track.hidden }"
            :data-track-id="row.track.id"
            @pointerdown.self="ix.startLane"
            @contextmenu.self="laneMenu($event, row.track)"
          >
            <TimelineClip
              v-for="c in visibleClips(row.track)"
              :key="c.id"
              :clip="shown(c)"
              :track="row.track"
              :media="media.get(mediaIdOf(c))"
              :runtime="project.runtime[mediaIdOf(c)]"
              :zoom="tl.zoom"
              :fps="tl.fps"
              :height="row.height - 2"
              :selected="selectedSet.has(c.id)"
              :view="view"
              :drop-target="ix.drag.s.kind === 'dropEffect' && ix.drag.s.clipId === c.id"
              :class="{ moving: movingIds.has(c.id) }"
              :style="{ left: `${shown(c).start * tl.zoom}px` }"
              @pointerdown.stop="(e: PointerEvent) => {
                const h = (e.target as HTMLElement).dataset.handle as 'start' | 'end' | undefined;
                ix.startClip(e, c, row.track, h ?? null);
              }"
              @contextmenu.stop="clipMenu($event, c)"
            />
            <button
              v-for="tr in row.track.transitions ?? []"
              :key="tr.id"
              type="button"
              class="transition"
              :class="{ selected: tl.selectedTransition === tr.id }"
              :style="transitionStyle(row.track, tr)"
              :title="`${row.track.kind === 'audio' ? 'Fundido cruzado' : transitionLabel(tr.kind)} · ${(tr.frames / tl.fps).toFixed(1).replace('.', ',')} s`"
              :aria-label="`Transición: ${row.track.kind === 'audio' ? 'Fundido cruzado' : transitionLabel(tr.kind)}`"
              @pointerdown.stop
              @click.stop="selectTransition(tr.id)"
              @contextmenu.stop.prevent="transitionMenu($event, tr.id)"
            >
              <span class="tr-icon" />
            </button>
            <div
              v-if="ix.drag.s.kind === 'dropTransition' && ix.drag.s.trackId === row.track.id"
              class="cut-target"
              :style="{ left: `${ix.drag.s.at * tl.zoom}px` }"
            />
          </div>
        </div>

        <!-- Capas superpuestas -->
        <div class="overlay" :style="{ left: `${HEADER_W}px`, top: `${RULER_H}px`, height: `${rowsHeight}px` }">
          <div
            v-if="tl.inPoint != null || tl.outPoint != null"
            class="range-shade"
            :style="{ left: `${(tl.inPoint ?? 0) * tl.zoom}px`, width: `${((tl.outPoint ?? tl.duration) - (tl.inPoint ?? 0)) * tl.zoom}px` }"
          />
          <div v-for="m in tl.timeline.markers" :key="m.id" class="marker-line" :style="{ left: `${m.frame * tl.zoom}px`, '--mc': m.color }" />
          <div
            v-for="g in ix.moveGhosts.value"
            :key="g.id"
            class="ghost"
            :class="{ 'new-track': g.newTrack }"
            :style="{ left: `${g.left}px`, top: `${g.top + 1}px`, width: `${g.width}px`, height: `${g.height - 2}px` }"
          />
          <div
            v-for="g in ix.dropGhosts.value"
            :key="g.id"
            class="ghost drop"
            :style="{ left: `${g.left}px`, top: `${g.top + 1}px`, width: `${g.width}px`, height: `${g.height - 2}px` }"
          >
            <span>{{ g.name }}</span>
          </div>
          <div v-if="ix.snapLine.value != null" class="snap-line" :style="{ left: `${ix.snapLine.value * tl.zoom}px` }" />
          <div v-if="slipInfo" class="slip-tip num" :style="{ left: `${slipInfo.left}px` }">
            Entrada {{ slipInfo.seconds.toFixed(2).replace(".", ",") }} s
          </div>
        </div>
        <div class="playhead" :style="{ left: `${HEADER_W + tl.playhead * tl.zoom}px`, height: `${RULER_H + rowsHeight}px` }" />
        <div v-if="marquee" class="marquee" :style="{ left: `${marquee.left}px`, top: `${marquee.top}px`, width: `${marquee.width}px`, height: `${marquee.height}px` }" />
      </div>

      <div v-if="isEmpty && ix.drag.s.kind === 'none'" class="empty" :style="{ left: `${HEADER_W}px` }">
        <p class="e-title">Arrastra aquí vídeos, audio o imágenes de la biblioteca</p>
        <p class="faint">También puedes pulsar <kbd>+</kbd> en una miniatura para añadirla en el cabezal.</p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.timeline {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  outline: none;
}

.toolbar {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 8px;
  height: 40px;
  padding: 0 8px;
  border-bottom: 1px solid var(--line);
}

.group {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
}

.group.right {
  justify-content: flex-end;
}

.tool {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px;
  border: 0;
  border-radius: var(--r-control);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-12);
  white-space: nowrap;
}

.tool svg {
  width: 15px;
  height: 15px;
  flex: none;
}

.tool:hover:not(:disabled) {
  background: var(--hover);
  color: var(--text);
}

.tool:disabled {
  opacity: 0.4;
}

.tool.icon {
  padding: 0 6px;
}

.center {
  display: flex;
  align-items: baseline;
  gap: 6px;
}

.tc {
  font-size: var(--fs-15);
}

.total {
  font-size: var(--fs-12);
}

.zoom {
  width: 100px;
  accent-color: var(--accent);
}

.divider {
  width: 1px;
  height: 16px;
  margin: 0 4px;
  background: var(--line-strong);
}

.scroller {
  position: relative;
  overflow: auto;
  background: var(--panel);
}

.canvas {
  position: relative;
  min-height: 100%;
}

.ruler-row {
  position: sticky;
  top: 0;
  z-index: 6;
  display: flex;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
}

.corner {
  position: sticky;
  left: 0;
  z-index: 7;
  flex: none;
  background: var(--panel);
  border-right: 1px solid var(--line);
}

.ruler {
  position: relative;
  flex: none;
  cursor: text;
  overflow: hidden;
}

.ruler-canvas {
  position: absolute;
  top: 0;
  bottom: 0;
}

.range {
  position: absolute;
  bottom: 0;
  height: 6px;
  background: color-mix(in oklab, var(--accent) 55%, transparent);
  border-radius: 2px;
}

.marker {
  position: absolute;
  bottom: 2px;
  width: 11px;
  height: 13px;
  margin-left: -5px;
  padding: 0;
  border: 0;
  background: var(--mc);
  clip-path: polygon(0 0, 100% 0, 100% 65%, 50% 100%, 0 65%);
  cursor: pointer;
  z-index: 2;
}

.playhead-head {
  position: absolute;
  top: 0;
  width: 13px;
  height: 14px;
  margin-left: -6px;
  background: var(--accent);
  clip-path: polygon(0 0, 100% 0, 100% 60%, 50% 100%, 0 60%);
  pointer-events: none;
  z-index: 3;
}

.row {
  display: flex;
  border-bottom: 1px solid var(--line);
}

.row.first {
  border-top: 2px solid var(--line-strong);
}

.track-header {
  position: sticky;
  left: 0;
  z-index: 4;
  flex: none;
  border-right: 1px solid var(--line);
}

.lane {
  position: relative;
  flex: 1;
  background: var(--stage);
}

:root[data-theme="light"] .lane {
  background: #ececef;
}

.row.audio .lane {
  background: color-mix(in oklab, var(--stage) 92%, #1f5d4a);
}

.lane.locked {
  background-image: repeating-linear-gradient(135deg, transparent 0 8px, rgb(127 127 127 / 0.07) 8px 16px);
}

.lane.hidden :deep(.clip) {
  opacity: 0.4;
}

.clip.moving,
:deep(.clip.moving) {
  opacity: 0.35;
}

.overlay {
  position: absolute;
  right: 0;
  pointer-events: none;
  z-index: 3;
}

.range-shade {
  position: absolute;
  top: 0;
  bottom: 0;
  background: color-mix(in oklab, var(--accent) 9%, transparent);
  border-left: 1px solid color-mix(in oklab, var(--accent) 50%, transparent);
  border-right: 1px solid color-mix(in oklab, var(--accent) 50%, transparent);
}

.marker-line {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 1px;
  background: color-mix(in oklab, var(--mc) 50%, transparent);
}

.transition {
  position: absolute;
  top: 50%;
  z-index: 4;
  height: 22px;
  margin-top: -11px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: linear-gradient(90deg, rgb(255 255 255 / 0.85), rgb(255 255 255 / 0.25) 50%, rgb(255 255 255 / 0.85));
  box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45), 0 2px 6px rgb(0 0 0 / 0.4);
  cursor: pointer;
}

.transition:hover {
  background: linear-gradient(90deg, #fff, rgb(255 255 255 / 0.4) 50%, #fff);
}

.transition.selected {
  box-shadow: 0 0 0 2px var(--accent), 0 2px 6px rgb(0 0 0 / 0.4);
}

.tr-icon {
  position: absolute;
  inset: 5px 50%;
  width: 0;
  border-left: 1px dashed rgb(0 0 0 / 0.6);
}

.cut-target {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 5;
  width: 4px;
  margin-left: -2px;
  border-radius: 2px;
  background: #ffd166;
  box-shadow: 0 0 10px #ffd166;
  pointer-events: none;
}

.ghost {
  position: absolute;
  border-radius: 5px;
  background: color-mix(in oklab, var(--accent) 35%, transparent);
  box-shadow: inset 0 0 0 2px var(--accent);
}

.ghost.new-track {
  box-shadow: inset 0 0 0 2px var(--accent), 0 0 0 2px color-mix(in oklab, var(--accent) 40%, transparent);
}

.ghost.drop span {
  display: block;
  margin: 3px 6px;
  overflow: hidden;
  color: #fff;
  font-size: var(--fs-11);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.snap-line {
  position: absolute;
  top: -28px;
  bottom: 0;
  width: 1px;
  background: #ffd166;
  box-shadow: 0 0 4px #ffd166;
}

.slip-tip {
  position: absolute;
  top: -24px;
  padding: 2px 6px;
  border-radius: 4px;
  background: var(--raised);
  box-shadow: var(--shadow-pop);
  font-size: var(--fs-11);
  white-space: nowrap;
}

.playhead {
  position: absolute;
  top: 0;
  width: 1px;
  background: var(--accent);
  pointer-events: none;
  z-index: 5;
}

.marquee {
  position: absolute;
  z-index: 6;
  border: 1px solid var(--accent);
  background: color-mix(in oklab, var(--accent) 14%, transparent);
  pointer-events: none;
}

.empty {
  position: absolute;
  right: 0;
  top: 50%;
  transform: translateY(-30%);
  display: grid;
  justify-items: center;
  gap: 4px;
  pointer-events: none;
  text-align: center;
  font-size: var(--fs-12);
}

.e-title {
  color: var(--text-2);
  font-size: var(--fs-13);
  font-weight: var(--fw-medium);
}

.scroller.dragging {
  cursor: grabbing;
}
</style>
