<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Unlink } from "@lucide/vue";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { usePlayback } from "@/stores/playback";
import { useJobs } from "@/stores/jobs";
import { audibleClipsAt, clipEnd, sourceSecondsAt, upcomingClips, videoLayersAt } from "@/lib/timeline";
import { mediaErrorReason, pickSource } from "@/lib/mediaSource";
import { logError } from "@/lib/log";
import { resumeAudio, setElementGain } from "@/lib/audioGraph";
import * as flows from "@/lib/workflows";
import type { Clip, MediaItem, Uuid } from "@/lib/types";

// Reproduce la línea de tiempo. Cada clip visible (o que suena) tiene su propio
// elemento multimedia; los próximos se precargan ya colocados en su punto de
// entrada para que los cortes no den saltos. Un reloj maestro avanza el cabezal
// y corrige la deriva de cada elemento.

const props = defineProps<{ zoom: "fit" | "fill" | "actual"; safeAreas: boolean }>();

const tl = useTimeline();
const project = useProject();
const playback = usePlayback();
const jobs = useJobs();

const stage = ref<HTMLElement | null>(null);
const stageSize = ref({ w: 0, h: 0 });
const elements = new Map<Uuid, HTMLMediaElement>();

const settings = computed(() => project.project!.settings);
const media = computed(() => project.mediaById as Map<Uuid, MediaItem>);
const LOOKAHEAD_S = 2;

/** Rectángulo del fotograma del proyecto dentro del escenario. */
const frame = computed(() => {
  const { w: sw, h: sh } = stageSize.value;
  const { width: w, height: h } = settings.value;
  if (!sw || !sh) return null;
  const scale = props.zoom === "fit" ? Math.min(sw / w, sh / h) : props.zoom === "fill" ? Math.max(sw / w, sh / h) : 1 / (window.devicePixelRatio || 1);
  const fw = w * scale;
  const fh = h * scale;
  return { left: (sw - fw) / 2, top: (sh - fh) / 2, width: fw, height: fh, scale };
});
defineExpose({ frame });

interface Slot {
  clip: Clip;
  mediaId: Uuid;
  kind: "video" | "image" | "audio";
  z: number;
  active: boolean;
  /** El elemento aporta sonido. */
  audible: boolean;
  src: string | null;
  proxy: boolean;
  offline: boolean;
  preparing: boolean;
}

/** Elementos necesarios en el fotograma actual (activos y precargados). */
const slots = computed<Slot[]>(() => {
  const t = tl.timeline;
  const f = tl.playhead;
  const out = new Map<Uuid, Slot>();
  const make = (clip: Clip, z: number, active: boolean, isAudioTrack: boolean): Slot | null => {
    const m = media.value.get(clip.source.mediaId);
    if (!m) return null;
    const rt = project.runtime[m.id];
    const src = pickSource(m, rt, { preferProxy: playback.preferProxy, nativeFailed: playback.nativeFailed });
    return {
      clip,
      mediaId: m.id,
      kind: isAudioTrack ? "audio" : m.kind === "image" ? "image" : "video",
      z,
      active,
      audible: false,
      src: src?.url ?? null,
      proxy: src?.proxy ?? false,
      offline: !rt?.online,
      preparing: !src && !!rt?.online && !!jobs.forMedia(m.id, "proxy"),
    };
  };
  for (const layer of videoLayersAt(t, f)) {
    const s = make(layer.clip, layer.z, true, false);
    if (s) out.set(layer.clip.id, s);
  }
  for (const a of audibleClipsAt(t, f, media.value)) {
    const existing = out.get(a.clip.id);
    if (existing) existing.audible = true;
    else {
      const s = make(a.clip, a.z, true, a.track.kind === "audio");
      if (s) {
        s.audible = true;
        out.set(a.clip.id, s);
      }
    }
  }
  // Precarga de los clips que empiezan pronto.
  for (const c of upcomingClips(t, f, Math.round(LOOKAHEAD_S * tl.fps))) {
    if (out.has(c.id)) continue;
    const track = t.tracks.find((tr) => tr.clips.some((x) => x.id === c.id))!;
    if (track.kind === "video" && track.hidden && media.value.get(c.source.mediaId)?.kind !== "video") continue;
    const s = make(c, t.tracks.indexOf(track) + 1, false, track.kind === "audio");
    if (s) out.set(c.id, s);
  }
  return [...out.values()].sort((a, b) => a.z - b.z);
});

const visibleLayers = computed(() => slots.value.filter((s) => s.active && s.kind !== "audio" && videoLayersAt(tl.timeline, tl.playhead).some((l) => l.clip.id === s.clip.id)));
const missingLayer = computed(() => visibleLayers.value.find((s) => s.offline || (!s.src && !s.preparing)));
const preparingLayer = computed(() => visibleLayers.value.find((s) => s.preparing));

function bind(id: Uuid, el: unknown) {
  if (el instanceof HTMLMediaElement) elements.set(id, el);
  else elements.delete(id);
}

// --- Sincronización ---

function expectedTime(clip: Clip, f: number, center: boolean): number {
  return Math.max(0, sourceSecondsAt(clip, center ? f + 0.5 : f, tl.rate));
}

function applyAudio(el: HTMLMediaElement, slot: Slot) {
  const silent = !slot.audible || playback.muted;
  setElementGain(el, silent ? 0 : slot.clip.volume * playback.volume);
}

function sync(f: number, playing: boolean) {
  for (const slot of slots.value) {
    const el = elements.get(slot.clip.id);
    if (!el || !slot.src) continue;
    applyAudio(el, slot);
    if (Math.abs(el.playbackRate - tl.playRate) > 0.001) el.playbackRate = tl.playRate;
    const covers = f >= slot.clip.start && f < clipEnd(slot.clip);
    if (covers) {
      const want = expectedTime(slot.clip, f, !playing);
      if (playing) {
        if (el.paused) {
          if (Math.abs(el.currentTime - want) > 0.04) el.currentTime = want;
          void el.play().catch(() => {});
        } else if (Math.abs(el.currentTime - want) > 0.15 * tl.playRate) {
          el.currentTime = want;
        }
      } else {
        if (!el.paused) el.pause();
        if (Math.abs(el.currentTime - want) > 0.5 / tl.fps) el.currentTime = want;
      }
    } else {
      // Precargado: en pausa y en su punto de entrada.
      if (!el.paused) el.pause();
      const start = expectedTime(slot.clip, slot.clip.start, false);
      if (Math.abs(el.currentTime - start) > 0.05) el.currentTime = start;
    }
  }
}

let raf = 0;
let startTime = 0;
let startFrame = 0;

function tick(now: number) {
  const f = startFrame + ((now - startTime) / 1000) * tl.fps * tl.playRate;
  const end = tl.outPoint != null && startFrame < tl.outPoint ? tl.outPoint : tl.duration;
  if (f >= end) {
    tl.seek(end);
    tl.playing = false;
    return;
  }
  const whole = Math.floor(f);
  if (whole !== tl.playhead) tl.playhead = whole;
  sync(f, true);
  raf = requestAnimationFrame(tick);
}

function start() {
  if (tl.duration <= 0) {
    tl.playing = false;
    return;
  }
  if (tl.playhead >= tl.duration - 1) tl.seek(tl.inPoint ?? 0);
  resumeAudio();
  startFrame = tl.playhead;
  startTime = performance.now();
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(tick);
}

function stop() {
  cancelAnimationFrame(raf);
  for (const el of elements.values()) if (!el.paused) el.pause();
  sync(tl.playhead, false);
}

watch(
  () => tl.playing,
  (p) => (p ? start() : stop()),
);

// En pausa, cualquier cambio de posición o de la línea de tiempo se refleja al instante.
watch(
  () => [tl.playhead, tl.timeline, playback.volume, playback.muted] as const,
  () => {
    if (!tl.playing) requestAnimationFrame(() => sync(tl.playhead, false));
  },
);

// Si cambia la velocidad durante la reproducción, el reloj continúa desde aquí.
watch(
  () => tl.playRate,
  () => {
    if (tl.playing) {
      startFrame = tl.playhead;
      startTime = performance.now();
    }
  },
);

function onLoaded(slot: Slot) {
  requestAnimationFrame(() => sync(tl.playing ? tl.playhead : tl.playhead, tl.playing));
  void slot;
}

function onError(slot: Slot, e: Event) {
  const el = e.target as HTMLMediaElement;
  logError(`Programa: «${media.value.get(slot.mediaId)?.name}» (${slot.proxy ? "proxy" : "original"}): ${mediaErrorReason(el)}`);
  if (!slot.proxy) {
    playback.nativeFailed.add(slot.mediaId);
    const rt = project.runtime[slot.mediaId];
    if (!rt?.proxy && !jobs.forMedia(slot.mediaId, "proxy")) void flows.generateProxy(slot.mediaId);
  }
}

let observer: ResizeObserver | undefined;
onMounted(() => {
  observer = new ResizeObserver(([entry]) => {
    if (entry) stageSize.value = { w: entry.contentRect.width, h: entry.contentRect.height };
  });
  if (stage.value) observer.observe(stage.value);
  requestAnimationFrame(() => sync(tl.playhead, false));
});

onBeforeUnmount(() => {
  observer?.disconnect();
  tl.playing = false;
  cancelAnimationFrame(raf);
});
</script>

<template>
  <div ref="stage" class="program">
    <div
      v-if="frame"
      class="frame"
      :style="{ left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` }"
    >
      <template v-for="s in slots" :key="s.clip.id">
        <video
          v-if="s.kind === 'video' && s.src"
          :ref="(el) => bind(s.clip.id, el)"
          :src="s.src"
          crossorigin="anonymous"
          class="layer"
          :class="{ shown: visibleLayers.includes(s) }"
          :style="{ zIndex: s.z }"
          preload="auto"
          playsinline
          disablepictureinpicture
          @loadedmetadata="onLoaded(s)"
          @error="onError(s, $event)"
        />
        <img
          v-else-if="s.kind === 'image' && s.src"
          :src="s.src"
          alt=""
          draggable="false"
          class="layer"
          :class="{ shown: visibleLayers.includes(s) }"
          :style="{ zIndex: s.z }"
        />
        <audio
          v-else-if="s.kind === 'audio' && s.src"
          :ref="(el) => bind(s.clip.id, el)"
          :src="s.src"
          crossorigin="anonymous"
          preload="auto"
          @loadedmetadata="onLoaded(s)"
          @error="onError(s, $event)"
        />
      </template>

      <div v-if="missingLayer" class="notice bad">
        <Unlink :size="18" />
        <span>{{ missingLayer.offline ? "Medio ausente" : "Este formato necesita un proxy" }}: {{ media.get(missingLayer.mediaId)?.name }}</span>
      </div>
      <div v-else-if="preparingLayer" class="notice">
        <span>Preparando la previsualización de {{ media.get(preparingLayer.mediaId)?.name }}…</span>
      </div>
      <div v-if="tl.timeline.tracks.every((t) => !t.clips.length)" class="empty-frame">
        <span>La línea de tiempo está vacía</span>
      </div>

      <div v-if="safeAreas" class="safe" aria-hidden="true">
        <div class="action" />
        <div class="title-safe" />
        <div class="cross" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.program {
  position: absolute;
  inset: 0;
  overflow: hidden;
}

.frame {
  position: absolute;
  overflow: hidden;
  background: #000;
}

.layer {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  visibility: hidden;
}

.layer.shown {
  visibility: visible;
}

.notice {
  position: absolute;
  left: 50%;
  bottom: 12px;
  z-index: 50;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: 90%;
  padding: 6px 12px;
  border-radius: var(--r-control);
  background: rgb(0 0 0 / 0.72);
  color: #fff;
  font-size: var(--fs-12);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.notice.bad {
  color: #ffb3b3;
}

.empty-frame {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: rgb(255 255 255 / 0.4);
  font-size: var(--fs-13);
}

.safe {
  position: absolute;
  inset: 0;
  z-index: 60;
  pointer-events: none;
}

.safe .action,
.safe .title-safe {
  position: absolute;
  border: 1px dashed rgb(255 255 255 / 0.45);
}

.safe .action {
  inset: 3.5%;
}

.safe .title-safe {
  inset: 5%;
  border-style: solid;
  border-color: rgb(255 255 255 / 0.3);
}

.safe .cross {
  position: absolute;
  left: 50%;
  top: 50%;
  width: 24px;
  height: 24px;
  margin: -12px 0 0 -12px;
  background:
    linear-gradient(rgb(255 255 255 / 0.5), rgb(255 255 255 / 0.5)) center / 1px 100% no-repeat,
    linear-gradient(rgb(255 255 255 / 0.5), rgb(255 255 255 / 0.5)) center / 100% 1px no-repeat;
}
</style>
