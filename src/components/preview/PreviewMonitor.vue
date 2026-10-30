<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import {
  ChevronFirst,
  ChevronLast,
  Camera,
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
import { logError } from "@/lib/log";
import { combo, isTyping, modalOpen } from "@/lib/keys";
import { frameAt, formatFps, formatTimecode, secondsForFrame } from "@/lib/timecode";
import { displaySize } from "@/lib/format";
import { mediaErrorReason, pickSource } from "@/lib/mediaSource";
import type { Rational } from "@/lib/types";
import * as flows from "@/lib/workflows";
import { useProject } from "@/stores/project";
import { useJobs } from "@/stores/jobs";
import { useUi } from "@/stores/ui";
import { useApp } from "@/stores/app";
import { useTimeline } from "@/stores/timeline";
import { usePlayback } from "@/stores/playback";
import Timecode from "./Timecode.vue";
import Scrubber from "./Scrubber.vue";
import ProgramView from "./ProgramView.vue";
import AudioMeter from "./AudioMeter.vue";
import WaveformCanvas from "@/components/common/WaveformCanvas.vue";
import AstraMark from "@/components/shell/AstraMark.vue";

const project = useProject();
const jobs = useJobs();
const ui = useUi();
const app = useApp();
const tl = useTimeline();
const playback = usePlayback();

type Zoom = "fit" | "fill" | "actual";
const SPEEDS = [0.25, 0.5, 1, 1.5, 2, 4];

const monitorEl = ref<HTMLElement | null>(null);
const stageEl = ref<HTMLElement | null>(null);
const wrapEl = ref<HTMLElement | null>(null);
const media = ref<HTMLVideoElement | HTMLAudioElement | null>(null);
const programRef = ref<InstanceType<typeof ProgramView> | null>(null);

const zoom = ref<Zoom>("fit");

/** Estado del reproductor del medio de origen. */
const src = reactive({
  playing: false,
  current: 0,
  duration: 0,
  rate: 1,
  intrinsic: { w: 0, h: 0 },
  stage: { w: 0, h: 0 },
  loading: false,
  error: null as string | null,
  scrubbing: false,
  wasPlaying: false,
});
let restoreTime: number | null = null;
let autoPlayAfterLoad = false;

const program = computed(() => tl.monitor === "program" && project.isOpen);
const item = computed(() => project.previewMedia);
const runtime = computed(() => (item.value ? project.runtime[item.value.id] : undefined));
const proxyJob = computed(() => (item.value ? jobs.forMedia(item.value.id, "proxy") : undefined));

const sourceRate = computed<Rational>(() => {
  const v = item.value?.info.video;
  // Con frecuencia variable, el código de tiempo usa la del proyecto.
  if (item.value?.kind === "video" && v?.frameRate && !v.variableFrameRate) return v.frameRate;
  return project.project?.settings.frameRate ?? { num: 30, den: 1 };
});

const source = computed(() =>
  item.value ? pickSource(item.value, runtime.value, { preferProxy: playback.preferProxy, nativeFailed: playback.nativeFailed }) : null,
);

const view = computed<"program" | "empty" | "offline" | "preparing" | "needs-proxy" | "image" | "audio" | "video">(() => {
  if (program.value) return "program";
  const m = item.value;
  if (!m) return "empty";
  if (!runtime.value?.online) return "offline";
  if (!source.value) return proxyJob.value ? "preparing" : "needs-proxy";
  return m.kind;
});

/** Controles comunes: actúan sobre el medio o sobre la línea de tiempo según el modo. */
const ctl = computed(() =>
  program.value
    ? {
        playing: tl.playing,
        current: tl.playhead / tl.fps,
        duration: tl.duration / tl.fps,
        rate: tl.rate,
        speed: tl.playRate,
        enabled: tl.duration > 0,
      }
    : {
        playing: src.playing,
        current: src.current,
        duration: src.duration,
        rate: sourceRate.value,
        speed: src.rate,
        enabled: view.value === "video" || view.value === "audio",
      },
);

/** Rectángulo del medio de origen dentro del escenario. */
const frame = computed(() => {
  const { w: sw, h: sh } = src.stage;
  let { w, h } = src.intrinsic;
  if ((!w || !h) && item.value?.info.video) [w, h] = displaySize(item.value.info.video);
  if (!w || !h || !sw || !sh) return null;
  let scale: number;
  if (zoom.value === "fit") scale = Math.min(sw / w, sh / h);
  else if (zoom.value === "fill") scale = Math.max(sw / w, sh / h);
  else scale = 1 / (window.devicePixelRatio || 1);
  const fw = w * scale;
  const fh = h * scale;
  return { left: (sw - fw) / 2, top: (sh - fh) / 2, width: fw, height: fh, scale };
});

const zoomPercent = computed(() => {
  const f = program.value ? programRef.value?.frame : frame.value;
  return f ? Math.round(f.scale * (window.devicePixelRatio || 1) * 100) : null;
});

// --- Reproductor del medio de origen ---

let frameHandle = 0;
let frameEl: HTMLMediaElement | null = null;
let frameKind: "video" | "raf" | null = null;

/** Cancela el bucle de seguimiento pendiente (un solo bucle a la vez). */
function stopTicking() {
  if (frameKind === "video" && frameEl instanceof HTMLVideoElement && "cancelVideoFrameCallback" in frameEl) frameEl.cancelVideoFrameCallback(frameHandle);
  else if (frameKind === "raf") cancelAnimationFrame(frameHandle);
  frameKind = null;
  frameEl = null;
}

function tick() {
  stopTicking();
  const el = media.value;
  if (!el) return;
  if (!src.scrubbing) src.current = el.currentTime;
  if (el instanceof HTMLVideoElement && "requestVideoFrameCallback" in el) {
    frameEl = el;
    frameKind = "video";
    frameHandle = el.requestVideoFrameCallback((_now, meta) => {
      frameKind = null;
      if (!src.scrubbing) src.current = meta.mediaTime;
      if (!el.paused) tick();
    });
  } else if (!el.paused) {
    frameEl = el;
    frameKind = "raf";
    frameHandle = requestAnimationFrame(tick);
  }
}

function onLoadedMetadata() {
  const el = media.value;
  if (!el) return;
  src.loading = false;
  src.error = null;
  src.duration = Number.isFinite(el.duration) ? el.duration : item.value?.info.duration ?? 0;
  if (el instanceof HTMLVideoElement) src.intrinsic = { w: el.videoWidth, h: el.videoHeight };
  el.playbackRate = src.rate;
  applyVolume();
  if (restoreTime != null) {
    el.currentTime = Math.min(restoreTime, src.duration);
    restoreTime = null;
  }
  src.current = el.currentTime;
  if (autoPlayAfterLoad) {
    autoPlayAfterLoad = false;
    void el.play().catch(() => {});
  }
}

function onMediaError() {
  const m = item.value;
  const el = media.value;
  src.loading = false;
  src.playing = false;
  if (!m || !el) return;
  const reason = mediaErrorReason(el);
  logError(`Vista previa de «${m.name}» (${source.value?.proxy ? "proxy" : "original"}): ${reason}`);
  // El reproductor de este equipo no admite el original: se pasa al proxy.
  if (source.value && !source.value.proxy) {
    restoreTime = el.currentTime || 0;
    playback.nativeFailed.add(m.id);
    if (!runtime.value?.proxy && !proxyJob.value) void flows.generateProxy(m.id);
    return;
  }
  src.error = `No se pudo reproducir el proxy de este medio (${reason}).`;
}

/** Respaldo: si el bucle de fotogramas se queda sin avisos (equipo saturado), el tiempo sigue avanzando. */
function onTimeUpdate() {
  const el = media.value;
  if (el && !src.scrubbing && !el.paused && Math.abs(el.currentTime - src.current) > 0.3) {
    src.current = el.currentTime;
    if (frameKind === null) tick();
  }
}

function onPlay() {
  src.playing = true;
  tick();
}

function onPause() {
  src.playing = false;
  stopTicking();
  if (media.value) src.current = media.value.currentTime;
}

watch(source, (next, prev) => {
  if (prev && next && prev.url !== next.url && media.value) {
    // Cambio original ↔ proxy del mismo medio: conserva la posición.
    restoreTime = media.value.currentTime;
    autoPlayAfterLoad = src.playing;
  }
  src.loading = !!next && (item.value?.kind === "video" || item.value?.kind === "audio");
  src.error = null;
});

watch(
  () => item.value?.id,
  () => {
    src.current = 0;
    src.duration = item.value?.info.duration ?? 0;
    src.intrinsic = { w: 0, h: 0 };
    src.playing = false;
    src.error = null;
    restoreTime = null;
    autoPlayAfterLoad = false;
  },
);

// Al pasar al programa se detiene el medio, y viceversa.
watch(program, (p) => {
  if (p) media.value?.pause();
  else tl.playing = false;
});

function applyVolume() {
  if (!media.value) return;
  media.value.volume = playback.volume;
  media.value.muted = playback.muted;
}
watch(() => [playback.volume, playback.muted], applyVolume);

// --- Controles comunes ---

function togglePlay() {
  if (program.value) {
    tl.playing = !tl.playing;
    return;
  }
  const el = media.value;
  if (!el || view.value === "image") return;
  if (el.paused) {
    if (el.ended || el.currentTime >= src.duration - 0.01) el.currentTime = 0;
    void el.play().catch(() => {});
  } else el.pause();
}

function seek(t: number) {
  if (program.value) {
    tl.seek(Math.round(Math.min(Math.max(0, t), ctl.value.duration) * tl.fps));
    return;
  }
  const el = media.value;
  if (!el) return;
  const clamped = Math.min(Math.max(0, t), src.duration || el.duration || 0);
  el.currentTime = clamped;
  src.current = clamped;
}

function stepFrames(n: number) {
  if (program.value) {
    tl.playing = false;
    tl.seek(Math.min(tl.duration, tl.playhead + n));
    return;
  }
  const el = media.value;
  if (!el) return;
  el.pause();
  const f = frameAt(src.current, sourceRate.value) + n;
  const maxFrame = Math.max(0, frameAt(src.duration, sourceRate.value) - 1);
  seek(secondsForFrame(Math.min(maxFrame, Math.max(0, f)), sourceRate.value));
}

function setRate(r: number) {
  if (program.value) {
    tl.playRate = r;
    return;
  }
  src.rate = r;
  if (media.value) media.value.playbackRate = r;
}

/** L: reproducir y acelerar; K: detener; J: retroceder un segundo y frenar. */
function shuttle(dir: "J" | "K" | "L") {
  const playing = ctl.value.playing;
  const speed = ctl.value.speed;
  if (dir === "K") {
    if (playing) togglePlay();
    setRate(1);
  } else if (dir === "L") {
    if (!playing) {
      setRate(1);
      togglePlay();
    } else setRate(Math.min(4, speed * 2));
  } else {
    if (playing && speed > 1) setRate(speed / 2);
    else {
      if (playing) togglePlay();
      seek(ctl.value.current - 1);
    }
  }
}

function toggleMute() {
  playback.muted = !playback.muted;
}

async function toggleFullscreen() {
  if (document.fullscreenElement) await document.exitFullscreen();
  else await wrapEl.value?.requestFullscreen();
}

function scrubStart() {
  if (program.value) {
    src.wasPlaying = tl.playing;
    tl.playing = false;
    return;
  }
  src.scrubbing = true;
  src.wasPlaying = src.playing;
  media.value?.pause();
}

function scrubSeek(t: number) {
  if (!program.value) src.current = t;
  seek(t);
}

function scrubEnd() {
  src.scrubbing = false;
  if (src.wasPlaying) {
    if (program.value) tl.playing = true;
    else void media.value?.play().catch(() => {});
  }
}

function onKey(e: KeyboardEvent) {
  if (isTyping(e) || modalOpen() || ui.contextMenu) return;
  if (!program.value && !item.value) return;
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
    "Shift+ArrowLeft": () => seek(ctl.value.current - 1),
    "Shift+ArrowRight": () => seek(ctl.value.current + 1),
    Home: () => seek(0),
    End: () => seek(ctl.value.duration),
    M: toggleMute,
    "Shift+F": () => void toggleFullscreen(),
  };
  // En la línea de tiempo, M añade un marcador (lo gestiona su panel).
  if (program.value && k === "M") return;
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

function setMode(mode: "source" | "program") {
  tl.monitor = mode;
}

let resizeObs: ResizeObserver | undefined;

onMounted(() => {
  window.addEventListener("keydown", onKey);
  resizeObs = new ResizeObserver(([entry]) => {
    if (entry) src.stage = { w: entry.contentRect.width, h: entry.contentRect.height };
  });
  if (stageEl.value) resizeObs.observe(stageEl.value);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  resizeObs?.disconnect();
  stopTicking();
});

function onImageLoad(e: Event) {
  const img = e.target as HTMLImageElement;
  src.intrinsic = { w: img.naturalWidth, h: img.naturalHeight };
}

const VolumeIcon = computed(() => (playback.muted || playback.volume === 0 ? VolumeX : playback.volume < 0.5 ? Volume1 : Volume2));

const title = computed(() => (program.value ? project.project?.name ?? "Línea de tiempo" : item.value?.name ?? "Monitor"));
const specs = computed(() => {
  if (program.value) {
    const s = project.project!.settings;
    return [`${s.width} × ${s.height}`, `${formatFps(s.frameRate)} fps`];
  }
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
const canPreferProxy = computed(() =>
  program.value
    ? project.media.some((m) => project.runtime[m.id]?.proxy)
    : !!runtime.value?.proxy && runtime.value.preview !== "needsProxy" && !playback.nativeFailed.has(item.value!.id),
);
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
        <div class="segmented mode" role="tablist" aria-label="Qué muestra el monitor">
          <button type="button" role="tab" :aria-selected="!program" :aria-pressed="!program" @click="setMode('source')">Medio</button>
          <button type="button" role="tab" :aria-selected="program" :aria-pressed="program" @click="setMode('program')">Línea de tiempo</button>
        </div>
        <h2 class="truncate">{{ title }}</h2>
        <span v-for="s in specs" :key="s" class="badge num">{{ s }}</span>
        <span v-if="!program && source?.proxy" class="badge accent" title="Se está reproduciendo una copia ligera para previsualizar. La exportación usará el original.">Proxy</span>
      </div>
      <div class="tools">
        <label v-if="canPreferProxy" class="proxy-toggle" title="Reproducir las copias ligeras en lugar de los originales (más fluido en equipos lentos)">
          <input v-model="playback.preferProxy" type="checkbox" class="switch" />
          <span>Usar proxies</span>
        </label>
        <div class="segmented" role="group" aria-label="Escala de la vista">
          <button type="button" :aria-pressed="zoom === 'fit'" title="Ajustar al monitor" @click="zoom = 'fit'">Ajustar</button>
          <button type="button" :aria-pressed="zoom === 'fill'" title="Rellenar el monitor" @click="zoom = 'fill'">Rellenar</button>
          <button type="button" :aria-pressed="zoom === 'actual'" title="Tamaño real (1:1 píxeles)" @click="zoom = 'actual'">100 %</button>
        </div>
        <button
          v-if="program"
          type="button"
          class="icon-btn"
          title="Capturar este fotograma como imagen"
          aria-label="Capturar fotograma"
          :disabled="tl.duration <= 0"
          @click="flows.captureFrameDialog(tl.playhead, formatTimecode(tl.playhead / tl.fps, tl.rate))"
        >
          <Camera />
        </button>
        <button type="button" class="icon-btn" :aria-pressed="ui.safeAreas" title="Guías de zona segura" aria-label="Guías de zona segura" @click="ui.safeAreas = !ui.safeAreas">
          <Frame />
        </button>
        <button type="button" class="icon-btn" title="Pantalla completa (Mayús+F)" aria-label="Pantalla completa" :disabled="view === 'empty'" @click="toggleFullscreen">
          <Expand />
        </button>
      </div>
    </header>

    <div ref="wrapEl" class="stage-wrap">
      <div ref="stageEl" class="stage" @dblclick="toggleFullscreen" @click="view === 'video' && togglePlay()">
        <ProgramView v-if="view === 'program'" ref="programRef" :zoom="zoom" :safe-areas="ui.safeAreas" />

        <template v-else-if="view === 'video' && source">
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
            @seeked="src.current = media?.currentTime ?? src.current"
            @timeupdate="onTimeUpdate"
            @waiting="src.loading = true"
            @playing="src.loading = false"
            @canplay="src.loading = false"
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
            @seeked="src.current = media?.currentTime ?? src.current"
          />
          <div class="audio-wave">
            <WaveformCanvas
              :item="item"
              :ready="!!runtime?.waveform"
              :progress="src.duration ? src.current / src.duration : 0"
              @seek="(f) => seek(f * src.duration)"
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
        <LoaderCircle v-if="src.loading && view === 'video'" :size="22" class="spin stage-spinner" />
        <p v-if="src.error && view !== 'program'" class="stage-error">{{ src.error }}</p>
      </div>
    </div>

    <footer class="transport" :class="{ disabled: !ctl.enabled }">
      <div class="row">
        <Timecode :seconds="ctl.current" :rate="ctl.rate" class="tc" />
        <div class="buttons">
          <button type="button" class="icon-btn" title="Ir al inicio (Inicio)" aria-label="Ir al inicio" @click="seek(0)"><ChevronFirst /></button>
          <button type="button" class="icon-btn" title="Fotograma anterior (←)" aria-label="Fotograma anterior" @click="stepFrames(-1)"><StepBack /></button>
          <button type="button" class="play" :title="ctl.playing ? 'Pausa (Espacio)' : 'Reproducir (Espacio)'" :aria-label="ctl.playing ? 'Pausa' : 'Reproducir'" @click="togglePlay">
            <Pause v-if="ctl.playing" :size="18" />
            <Play v-else :size="18" />
          </button>
          <button type="button" class="icon-btn" title="Fotograma siguiente (→)" aria-label="Fotograma siguiente" @click="stepFrames(1)"><StepForward /></button>
          <button type="button" class="icon-btn" title="Ir al final (Fin)" aria-label="Ir al final" @click="seek(ctl.duration)"><ChevronLast /></button>
        </div>
        <div class="right">
          <select :value="ctl.speed" class="select speed num" aria-label="Velocidad de reproducción" title="Velocidad de reproducción" @change="setRate(Number(($event.target as HTMLSelectElement).value))">
            <option v-for="sp in SPEEDS" :key="sp" :value="sp">{{ String(sp).replace(".", ",") }}×</option>
          </select>
          <div class="volume">
            <button type="button" class="icon-btn" :title="playback.muted ? 'Activar sonido (M)' : 'Silenciar (M)'" :aria-label="playback.muted ? 'Activar sonido' : 'Silenciar'" @click="toggleMute">
              <component :is="VolumeIcon" />
            </button>
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              :value="playback.muted ? 0 : playback.volume"
              aria-label="Volumen"
              @input="playback.setVolume(Number(($event.target as HTMLInputElement).value))"
            />
          </div>
          <AudioMeter v-if="program" class="meter" />
          <span v-if="zoomPercent" class="zoom faint num" title="Escala de la imagen">{{ zoomPercent }} %</span>
          <Timecode :seconds="ctl.duration" :rate="ctl.rate" class="tc-total" label="Duración" />
        </div>
      </div>
      <Scrubber
        :current="ctl.current"
        :duration="ctl.duration"
        :rate="ctl.rate"
        :disabled="!ctl.enabled"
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
  min-width: 0;
  overflow: hidden;
  container-type: inline-size;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  height: 44px;
  padding: 0 8px 0 10px;
}

.title {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.mode {
  flex: none;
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
.transport.disabled .right select {
  opacity: 0.4;
  pointer-events: none;
}

.row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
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
  overflow: hidden;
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

/* El monitor se adapta a su propio ancho, no al de la ventana. */
@container (max-width: 980px) {
  .meter {
    display: none;
  }

  .volume input {
    width: 56px;
  }
}

/* Sin esto, la columna derecha se desborda y tapa la velocidad de reproducción. */
@container (max-width: 900px) {
  .zoom {
    display: none;
  }
}

@container (max-width: 760px) {
  .head .badge,
  .volume input {
    display: none;
  }
}

@container (max-width: 640px) {
  .proxy-toggle span,
  .head h2 {
    display: none;
  }
}

@container (max-width: 540px) {
  .tools .segmented,
  .tc-total {
    display: none;
  }
}
</style>
