<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import {
  ChevronFirst,
  ChevronLast,
  Expand,
  Frame,
  LoaderCircle,
  Pause,
  Play,
  StepBack,
  StepForward,
  Unlink,
  Volume1,
  Volume2,
  VolumeX,
} from "@lucide/vue";
import { fileUrl } from "@/lib/api";
import { logError } from "@/lib/log";
import { combo, isTyping, modalOpen } from "@/lib/keys";
import { frameAt, formatFps, secondsForFrame } from "@/lib/timecode";
import { displaySize } from "@/lib/format";
import type { Rational } from "@/lib/types";
import * as flows from "@/lib/workflows";
import { useProject } from "@/stores/project";
import { useJobs } from "@/stores/jobs";
import { useUi } from "@/stores/ui";
import { useApp } from "@/stores/app";
import Timecode from "./Timecode.vue";
import Scrubber from "./Scrubber.vue";
import WaveformCanvas from "@/components/common/WaveformCanvas.vue";
import AstraMark from "@/components/shell/AstraMark.vue";

const project = useProject();
const jobs = useJobs();
const ui = useUi();
const app = useApp();

type Zoom = "fit" | "fill" | "actual";
const SPEEDS = [0.25, 0.5, 1, 1.5, 2, 4];

const monitorEl = ref<HTMLElement | null>(null);
const stageEl = ref<HTMLElement | null>(null);
const wrapEl = ref<HTMLElement | null>(null);
const media = ref<HTMLVideoElement | HTMLAudioElement | null>(null);

const state = reactive({
  playing: false,
  current: 0,
  duration: 0,
  rate: 1,
  zoom: "fit" as Zoom,
  intrinsic: { w: 0, h: 0 },
  stage: { w: 0, h: 0 },
  loading: false,
  error: null as string | null,
  muted: false,
  volume: readVolume(),
  scrubbing: false,
  wasPlaying: false,
});

/** Medios cuya reproducción directa falló en este equipo (se usará su proxy). */
const nativeFailed = reactive(new Set<string>());
const preferProxy = ref(false);
let restoreTime: number | null = null;
let autoPlayAfterLoad = false;

const item = computed(() => project.previewMedia);
const runtime = computed(() => (item.value ? project.runtime[item.value.id] : undefined));
const proxyJob = computed(() => (item.value ? jobs.forMedia(item.value.id, "proxy") : undefined));

const rate = computed<Rational>(() => {
  const v = item.value?.info.video;
  // Con frecuencia variable, el código de tiempo usa la del proyecto.
  if (item.value?.kind === "video" && v?.frameRate && !v.variableFrameRate) return v.frameRate;
  return project.project?.settings.frameRate ?? { num: 30, den: 1 };
});

/** Fuente que se reproduce: el original o su proxy. */
const source = computed<{ url: string; proxy: boolean } | null>(() => {
  const m = item.value;
  const rt = runtime.value;
  if (!m || !rt || !rt.online) return null;
  const needProxy = rt.preview === "needsProxy" || nativeFailed.has(m.id) || (preferProxy.value && !!rt.proxy);
  if (needProxy) return rt.proxy ? { url: fileUrl(rt.proxy), proxy: true } : null;
  return { url: fileUrl(m.path), proxy: false };
});

const view = computed<"empty" | "offline" | "preparing" | "needs-proxy" | "image" | "audio" | "video">(() => {
  const m = item.value;
  if (!m) return "empty";
  if (!runtime.value?.online) return "offline";
  if (!source.value) return proxyJob.value ? "preparing" : "needs-proxy";
  return m.kind;
});

/** Rectángulo donde se dibuja la imagen dentro del escenario (también para las guías). */
const frame = computed(() => {
  const { w: sw, h: sh } = state.stage;
  let { w, h } = state.intrinsic;
  if ((!w || !h) && item.value?.info.video) [w, h] = displaySize(item.value.info.video);
  if (!w || !h || !sw || !sh) return null;
  let scale: number;
  if (state.zoom === "fit") scale = Math.min(sw / w, sh / h);
  else if (state.zoom === "fill") scale = Math.max(sw / w, sh / h);
  else scale = 1 / (window.devicePixelRatio || 1);
  const fw = w * scale;
  const fh = h * scale;
  return { left: (sw - fw) / 2, top: (sh - fh) / 2, width: fw, height: fh, scale };
});

const zoomPercent = computed(() => (frame.value ? Math.round(frame.value.scale * (window.devicePixelRatio || 1) * 100) : null));

function readVolume(): number {
  try {
    const v = Number(localStorage.getItem("astra.preview.volume"));
    return Number.isFinite(v) && v >= 0 && v <= 1 && localStorage.getItem("astra.preview.volume") != null ? v : 0.9;
  } catch {
    return 0.9;
  }
}

// --- Ciclo de vida del elemento multimedia ---

let frameHandle = 0;

function tick() {
  const el = media.value;
  if (!el) return;
  if (!state.scrubbing) state.current = el.currentTime;
  if (el instanceof HTMLVideoElement && "requestVideoFrameCallback" in el) {
    frameHandle = el.requestVideoFrameCallback((_now, meta) => {
      if (!state.scrubbing) state.current = meta.mediaTime;
      if (!el.paused) tick();
    });
  } else if (!el.paused) {
    frameHandle = requestAnimationFrame(tick);
  }
}

function onLoadedMetadata() {
  const el = media.value;
  if (!el) return;
  state.loading = false;
  state.error = null;
  state.duration = Number.isFinite(el.duration) ? el.duration : item.value?.info.duration ?? 0;
  if (el instanceof HTMLVideoElement) state.intrinsic = { w: el.videoWidth, h: el.videoHeight };
  el.playbackRate = state.rate;
  el.volume = state.volume;
  el.muted = state.muted;
  if (restoreTime != null) {
    el.currentTime = Math.min(restoreTime, state.duration);
    restoreTime = null;
  }
  state.current = el.currentTime;
  if (autoPlayAfterLoad) {
    autoPlayAfterLoad = false;
    void el.play();
  }
}

const MEDIA_ERRORS: Record<number, string> = {
  1: "carga interrumpida",
  2: "error de red o de lectura",
  3: "error de decodificación",
  4: "formato no compatible",
};

function onMediaError() {
  const m = item.value;
  const el = media.value;
  state.loading = false;
  state.playing = false;
  if (!m || !el) return;
  const err = el.error;
  const reason = err ? `${MEDIA_ERRORS[err.code] ?? `código ${err.code}`}${err.message ? `: ${err.message}` : ""}` : "motivo desconocido";
  logError(`Vista previa de «${m.name}» (${source.value?.proxy ? "proxy" : "original"}): ${reason}`);
  // El reproductor de este equipo no admite el original: se pasa al proxy.
  if (source.value && !source.value.proxy) {
    restoreTime = el.currentTime || 0;
    nativeFailed.add(m.id);
    if (!runtime.value?.proxy && !proxyJob.value) void flows.generateProxy(m.id);
    return;
  }
  state.error = `No se pudo reproducir el proxy de este medio (${reason}).`;
}

function onPlay() {
  state.playing = true;
  tick();
}

function onPause() {
  state.playing = false;
  if (media.value) state.current = media.value.currentTime;
}

watch(source, (next, prev) => {
  if (prev && next && prev.url !== next.url && media.value) {
    // Cambio original ↔ proxy del mismo medio: conserva la posición.
    restoreTime = media.value.currentTime;
    autoPlayAfterLoad = state.playing;
  }
  state.loading = !!next && (item.value?.kind === "video" || item.value?.kind === "audio");
  state.error = null;
});

watch(
  () => item.value?.id,
  () => {
    state.current = 0;
    state.duration = item.value?.info.duration ?? 0;
    state.intrinsic = { w: 0, h: 0 };
    state.playing = false;
    state.error = null;
    restoreTime = null;
    autoPlayAfterLoad = false;
  },
);

// --- Controles ---

function togglePlay() {
  const el = media.value;
  if (!el || view.value === "image") return;
  if (el.paused) {
    if (el.ended || el.currentTime >= state.duration - 0.01) el.currentTime = 0;
    void el.play();
  } else el.pause();
}

function seek(t: number) {
  const el = media.value;
  if (!el) return;
  const clamped = Math.min(Math.max(0, t), state.duration || el.duration || 0);
  el.currentTime = clamped;
  state.current = clamped;
}

function stepFrames(n: number) {
  const el = media.value;
  if (!el) return;
  el.pause();
  const f = frameAt(state.current, rate.value) + n;
  const maxFrame = Math.max(0, frameAt(state.duration, rate.value) - 1);
  seek(secondsForFrame(Math.min(maxFrame, Math.max(0, f)), rate.value));
}

function setRate(r: number) {
  state.rate = r;
  if (media.value) media.value.playbackRate = r;
}

/** L: reproducir y acelerar; K: detener; J: retroceder un segundo y frenar. */
function shuttle(dir: "J" | "K" | "L") {
  const el = media.value;
  if (!el) return;
  if (dir === "K") {
    el.pause();
    setRate(1);
  } else if (dir === "L") {
    if (el.paused) {
      setRate(1);
      void el.play();
    } else setRate(Math.min(4, state.rate * 2));
  } else {
    if (!el.paused && state.rate > 1) setRate(state.rate / 2);
    else {
      el.pause();
      seek(state.current - 1);
    }
  }
}

function setVolume(v: number) {
  state.volume = v;
  state.muted = v === 0;
  if (media.value) {
    media.value.volume = v;
    media.value.muted = state.muted;
  }
  try {
    localStorage.setItem("astra.preview.volume", String(v));
  } catch {
    /* sin persistencia */
  }
}

function toggleMute() {
  state.muted = !state.muted;
  if (media.value) media.value.muted = state.muted;
}

async function toggleFullscreen() {
  if (document.fullscreenElement) await document.exitFullscreen();
  else await wrapEl.value?.requestFullscreen();
}

function scrubStart() {
  state.scrubbing = true;
  state.wasPlaying = state.playing;
  media.value?.pause();
}

function scrubSeek(t: number) {
  state.current = t;
  seek(t);
}

function scrubEnd() {
  state.scrubbing = false;
  if (state.wasPlaying) void media.value?.play();
}

function onKey(e: KeyboardEvent) {
  if (!item.value || isTyping(e) || modalOpen() || ui.contextMenu) return;
  const k = combo(e);
  const map: Record<string, () => void> = {
    Space: togglePlay,
    K: () => shuttle("K"),
    L: () => shuttle("L"),
    J: () => shuttle("J"),
    ArrowLeft: () => stepFrames(-1),
    ArrowRight: () => stepFrames(1),
    ",": () => stepFrames(-1),
    ".": () => stepFrames(1),
    "Shift+ArrowLeft": () => seek(state.current - 1),
    "Shift+ArrowRight": () => seek(state.current + 1),
    Home: () => seek(0),
    End: () => seek(state.duration),
    M: toggleMute,
    "Shift+F": () => void toggleFullscreen(),
  };
  const fn = map[k];
  if (fn && view.value !== "image") {
    e.preventDefault();
    fn();
  }
}

/** Al hacer clic en el monitor, las flechas pasan a mover fotogramas (no la biblioteca). */
function focusMonitor(e: PointerEvent) {
  const t = e.target as HTMLElement;
  if (!t.closest("input, select, textarea, button")) monitorEl.value?.focus({ preventScroll: true });
}

let resizeObs: ResizeObserver | undefined;

onMounted(() => {
  window.addEventListener("keydown", onKey);
  resizeObs = new ResizeObserver(([entry]) => {
    if (entry) state.stage = { w: entry.contentRect.width, h: entry.contentRect.height };
  });
  if (stageEl.value) resizeObs.observe(stageEl.value);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  resizeObs?.disconnect();
  cancelAnimationFrame(frameHandle);
});

// Las imágenes también necesitan su tamaño para las guías y el zoom.
function onImageLoad(e: Event) {
  const img = e.target as HTMLImageElement;
  state.intrinsic = { w: img.naturalWidth, h: img.naturalHeight };
}

watch(stageEl, async (el) => {
  await nextTick();
  if (el && resizeObs) resizeObs.observe(el);
});

const VolumeIcon = computed(() => (state.muted || state.volume === 0 ? VolumeX : state.volume < 0.5 ? Volume1 : Volume2));
const specs = computed(() => {
  const m = item.value;
  if (!m) return [] as string[];
  const out: string[] = [];
  if (m.info.video && m.kind !== "audio") {
    const [w, h] = displaySize(m.info.video);
    out.push(`${w} × ${h}`);
    if (m.kind === "video") out.push(`${formatFps(m.info.video.frameRate)} fps${m.info.video.variableFrameRate ? " variable" : ""}`);
  }
  return out;
});
</script>

<template>
  <section
    ref="monitorEl"
    class="monitor"
    tabindex="-1"
    aria-label="Monitor de previsualización"
    @pointerdown="focusMonitor"
  >
    <header class="head">
      <div class="title">
        <h2 class="truncate">{{ item?.name ?? "Monitor" }}</h2>
        <span v-for="s in specs" :key="s" class="badge num">{{ s }}</span>
        <span v-if="source?.proxy" class="badge accent" title="Se está reproduciendo una copia ligera para previsualizar. La exportación usará el original.">Proxy</span>
      </div>
      <div class="tools">
        <label v-if="runtime?.proxy && runtime.preview !== 'needsProxy' && !nativeFailed.has(item!.id)" class="proxy-toggle" title="Reproducir la copia ligera en lugar del original">
          <input v-model="preferProxy" type="checkbox" class="switch" />
          <span>Usar proxy</span>
        </label>
        <div class="segmented" role="group" aria-label="Escala de la vista">
          <button type="button" :aria-pressed="state.zoom === 'fit'" title="Ajustar al monitor" @click="state.zoom = 'fit'">Ajustar</button>
          <button type="button" :aria-pressed="state.zoom === 'fill'" title="Rellenar el monitor" @click="state.zoom = 'fill'">Rellenar</button>
          <button type="button" :aria-pressed="state.zoom === 'actual'" title="Tamaño real (1:1 píxeles)" @click="state.zoom = 'actual'">100 %</button>
        </div>
        <button type="button" class="icon-btn" :aria-pressed="ui.safeAreas" title="Guías de zona segura" aria-label="Guías de zona segura" @click="ui.safeAreas = !ui.safeAreas">
          <Frame />
        </button>
        <button type="button" class="icon-btn" title="Pantalla completa (Mayús+F)" aria-label="Pantalla completa" :disabled="!item" @click="toggleFullscreen">
          <Expand />
        </button>
      </div>
    </header>

    <div ref="wrapEl" class="stage-wrap">
      <div ref="stageEl" class="stage" @dblclick="toggleFullscreen" @click="view === 'video' && togglePlay()">
        <template v-if="view === 'video' && source">
          <video
            ref="media"
            :key="source.url"
            :src="source.url"
            class="frame"
            :style="frame ? { left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` } : {}"
            preload="auto"
            playsinline
            disablepictureinpicture
            @loadedmetadata="onLoadedMetadata"
            @error="onMediaError"
            @play="onPlay"
            @pause="onPause"
            @ended="onPause"
            @seeked="state.current = media?.currentTime ?? state.current"
            @waiting="state.loading = true"
            @playing="state.loading = false"
            @canplay="state.loading = false"
          />
        </template>

        <img
          v-else-if="view === 'image' && source"
          :key="source.url"
          :src="source.url"
          alt=""
          class="frame"
          draggable="false"
          :style="frame ? { left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` } : {}"
          @load="onImageLoad"
        />

        <div v-else-if="view === 'audio' && source && item" class="audio-view" @click.stop>
          <audio
            ref="media"
            :key="source.url"
            :src="source.url"
            preload="auto"
            @loadedmetadata="onLoadedMetadata"
            @error="onMediaError"
            @play="onPlay"
            @pause="onPause"
            @ended="onPause"
            @seeked="state.current = media?.currentTime ?? state.current"
          />
          <div class="audio-wave">
            <WaveformCanvas
              :item="item"
              :ready="!!runtime?.waveform"
              :progress="state.duration ? state.current / state.duration : 0"
              @seek="(f) => seek(f * state.duration)"
            />
          </div>
        </div>

        <div v-else-if="view === 'empty'" class="placeholder">
          <AstraMark class="ph-mark" />
          <p>Selecciona un medio de la biblioteca para verlo aquí.</p>
        </div>
        <div v-else-if="view === 'offline'" class="placeholder">
          <Unlink :size="26" class="bad" />
          <p>No se encuentra el archivo de «{{ item?.name }}».</p>
          <button type="button" class="btn small" @click.stop="flows.relinkMedia(item!.id)">Localizar archivo…</button>
        </div>
        <div v-else-if="view === 'preparing'" class="placeholder">
          <LoaderCircle :size="24" class="spin" />
          <p>Preparando una copia para previsualizar este formato…</p>
          <div class="ph-bar"><div :style="{ width: `${(proxyJob?.progress ?? 0) * 100}%` }" /></div>
        </div>
        <div v-else-if="view === 'needs-proxy'" class="placeholder">
          <p>Este formato no se puede reproducir directamente en la vista previa.</p>
          <button type="button" class="btn small primary" :disabled="app.ffmpegMissing" @click.stop="flows.generateProxy(item!.id)">Crear proxy de previsualización</button>
        </div>

        <div v-if="ui.safeAreas && frame && (view === 'video' || view === 'image')" class="safe" :style="{ left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` }" aria-hidden="true">
          <div class="action" />
          <div class="title-safe" />
          <div class="cross" />
        </div>
        <LoaderCircle v-if="state.loading && view === 'video'" :size="22" class="spin stage-spinner" />
        <p v-if="state.error" class="stage-error">{{ state.error }}</p>
      </div>
    </div>

    <footer class="transport" :class="{ disabled: view !== 'video' && view !== 'audio' }">
      <div class="row">
        <Timecode :seconds="state.current" :rate="rate" class="tc" />
        <div class="buttons">
          <button type="button" class="icon-btn" title="Ir al inicio (Inicio)" aria-label="Ir al inicio" @click="seek(0)"><ChevronFirst /></button>
          <button type="button" class="icon-btn" title="Fotograma anterior (←)" aria-label="Fotograma anterior" @click="stepFrames(-1)"><StepBack /></button>
          <button type="button" class="play" :title="state.playing ? 'Pausa (Espacio)' : 'Reproducir (Espacio)'" :aria-label="state.playing ? 'Pausa' : 'Reproducir'" @click="togglePlay">
            <Pause v-if="state.playing" :size="18" />
            <Play v-else :size="18" />
          </button>
          <button type="button" class="icon-btn" title="Fotograma siguiente (→)" aria-label="Fotograma siguiente" @click="stepFrames(1)"><StepForward /></button>
          <button type="button" class="icon-btn" title="Ir al final (Fin)" aria-label="Ir al final" @click="seek(state.duration)"><ChevronLast /></button>
        </div>
        <div class="right">
          <select :value="state.rate" class="select speed num" aria-label="Velocidad de reproducción" title="Velocidad de reproducción" @change="setRate(Number(($event.target as HTMLSelectElement).value))">
            <option v-for="sp in SPEEDS" :key="sp" :value="sp">{{ String(sp).replace(".", ",") }}×</option>
          </select>
          <div class="volume">
            <button type="button" class="icon-btn" :title="state.muted ? 'Activar sonido (M)' : 'Silenciar (M)'" :aria-label="state.muted ? 'Activar sonido' : 'Silenciar'" @click="toggleMute">
              <component :is="VolumeIcon" />
            </button>
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              :value="state.muted ? 0 : state.volume"
              aria-label="Volumen"
              @input="setVolume(Number(($event.target as HTMLInputElement).value))"
            />
          </div>
          <span v-if="zoomPercent" class="zoom faint num" title="Escala de la imagen">{{ zoomPercent }} %</span>
          <Timecode :seconds="state.duration" :rate="rate" class="tc-total" label="Duración" />
        </div>
      </div>
      <Scrubber
        :current="state.current"
        :duration="state.duration"
        :rate="rate"
        :disabled="view !== 'video' && view !== 'audio'"
        @seek="scrubSeek"
        @scrub-start="scrubStart"
        @scrub-end="scrubEnd"
      />
    </footer>
  </section>
</template>

<style scoped>
.monitor {
  outline: none;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  height: 44px;
  padding: 0 8px 0 14px;
}

.title {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

h2 {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
  min-width: 0;
}

.tools {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}

.proxy-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-right: 4px;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.stage-wrap {
  min-height: 0;
  padding: 0 8px;
  background: var(--panel);
}

.stage-wrap:fullscreen {
  padding: 0;
  background: #000;
}

.stage {
  position: relative;
  height: 100%;
  overflow: hidden;
  border-radius: 8px;
  background: var(--stage);
  box-shadow: inset 0 0 0 1px var(--line);
}

.stage-wrap:fullscreen .stage {
  border-radius: 0;
  background: #000;
  box-shadow: none;
}

.frame {
  position: absolute;
  display: block;
  background: #000;
}

.audio-view {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  padding: 10% 6%;
}

.audio-wave {
  width: 100%;
  height: min(220px, 60%);
  cursor: pointer;
}

.placeholder {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 12px;
  padding: 24px;
  text-align: center;
  color: var(--text-2);
}

.ph-mark {
  width: 38px;
  height: 38px;
  opacity: 0.35;
  filter: grayscale(0.6);
}

.ph-bar {
  width: 200px;
  height: 3px;
  border-radius: 2px;
  background: var(--line-strong);
  overflow: hidden;
}

.ph-bar > div {
  height: 100%;
  background: var(--accent);
  transition: width 200ms;
}

.bad {
  color: var(--danger);
}

.safe {
  position: absolute;
  pointer-events: none;
}

.safe .action,
.safe .title-safe {
  position: absolute;
  border: 1px dashed rgb(255 255 255 / 0.45);
}

/* Zona de acción 93 % y zona de títulos 90 % (SMPTE RP 2046-2). */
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

.stage-spinner {
  position: absolute;
  right: 14px;
  bottom: 14px;
  color: #fff;
  opacity: 0.8;
}

.stage-error {
  position: absolute;
  left: 50%;
  bottom: 16px;
  transform: translateX(-50%);
  padding: 6px 12px;
  border-radius: var(--r-control);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-12);
}

.spin {
  animation: spin 0.9s linear infinite;
}

.transport {
  display: grid;
  gap: 2px;
  padding: 8px 14px 6px;
}

.transport.disabled .buttons,
.transport.disabled .right select,
.transport.disabled .volume {
  opacity: 0.4;
  pointer-events: none;
}

.row {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 12px;
}

.tc {
  justify-self: start;
}

.buttons {
  display: flex;
  align-items: center;
  gap: 4px;
}

.play {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  margin: 0 4px;
  border: 0;
  border-radius: 50%;
  background: var(--text);
  color: var(--panel);
  transition: transform var(--dur-fast), background var(--dur-fast);
}

.play:hover {
  transform: scale(1.05);
}

.play:active {
  transform: scale(0.97);
}

.play svg {
  fill: currentColor;
}

.right {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-width: 0;
}

.speed {
  width: 64px;
  height: 26px;
  font-size: var(--fs-12);
}

.volume {
  display: flex;
  align-items: center;
}

.volume input {
  width: 70px;
  accent-color: var(--accent);
}

.zoom {
  font-size: var(--fs-11);
  min-width: 38px;
  text-align: right;
}

.tc-total {
  font-size: var(--fs-13);
  opacity: 0.7;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 1500px) {
  .zoom,
  .volume input {
    display: none;
  }
}
</style>
