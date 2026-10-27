<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Activity, EyeOff, Gauge, Link2, PaintBucket, Snowflake, Sparkles, Type, Unlink, VolumeX } from "@lucide/vue";
import type { Clip, MediaItem, MediaRuntime, Track } from "@/lib/types";
import { fileUrl } from "@/lib/api";
import { formatDuration } from "@/lib/timecode";
import { displaySize } from "@/lib/format";
import { fillCss } from "@/lib/look";
import { sourceUsAt } from "@/lib/speed";
import WaveformCanvas from "@/components/common/WaveformCanvas.vue";

// Un clip en la línea de tiempo. Solo dibuja la parte visible (tira de
// fotogramas y forma de onda) para que el coste no dependa de la duración.
const props = defineProps<{
  clip: Clip;
  track: Track;
  media: MediaItem | undefined;
  runtime: MediaRuntime | undefined;
  zoom: number;
  fps: number;
  height: number;
  selected: boolean;
  /** Fotogramas visibles de la línea de tiempo [inicio, fin). */
  view: [number, number];
  /** Se resalta al arrastrar un efecto encima. */
  dropTarget?: boolean;
}>();

const text = computed(() => (props.clip.source.type === "text" ? props.clip.source.text : null));
const fill = computed(() => (props.clip.source.type === "fill" ? props.clip.source.fill : null));
const styled = computed(() => {
  const l = props.clip.look;
  return !!l && (!!l.color || !!l.transform || l.opacity != null || !!l.animIn || !!l.animOut || !!l.fadeIn || !!l.fadeOut || !!l.fit || !!l.keyframes);
});

const width = computed(() => Math.max(2, props.clip.duration * props.zoom));

/** Fotogramas clave dentro del clip (de cualquier propiedad), en píxeles desde su borde. */
const keyMarks = computed(() => {
  const k = props.clip.look?.keyframes;
  if (!k) return [];
  const frames = new Set<number>();
  for (const list of Object.values(k)) for (const key of list ?? []) if (key.frame >= 0 && key.frame < props.clip.duration) frames.add(key.frame);
  return [...frames].sort((a, b) => a - b).map((f) => (f + 0.5) * props.zoom);
});
const offline = computed(() => props.runtime && !props.runtime.online);
const isAudioTrack = computed(() => props.track.kind === "audio");
const showEmbeddedWave = computed(
  () => !isAudioTrack.value && props.media?.kind === "video" && !!props.media.info.audio && !props.clip.audioDetached && props.height >= 50,
);
const label = computed(() => {
  if (text.value) return text.value.content.replace(/\s+/g, " ").trim() || "Texto";
  if (fill.value) return "Fondo";
  return props.media?.name ?? "Medio eliminado";
});

/** Tramo visible del clip, en fotogramas relativos a su inicio. */
const visible = computed<[number, number]>(() => {
  const a = Math.max(0, props.view[0] - props.clip.start);
  const b = Math.min(props.clip.duration, props.view[1] - props.clip.start);
  return [Math.max(0, a), Math.max(a, b)];
});

/** Segundo del medio a `rel` fotogramas del inicio (con la curva de velocidad, si hay). */
const sourceAt = (rel: number) =>
  props.clip.speedCurve && !props.clip.freeze
    ? sourceUsAt(props.clip, rel, { num: props.fps, den: 1 }) / 1e6
    : props.clip.sourceInUs / 1e6 + (rel / props.fps) * props.clip.speed;

// --- Tira de fotogramas ---
const strip = computed(() => (props.runtime?.filmstrip ? fileUrl(props.runtime.filmstrip) : null));
const stripCount = ref(0);
const aspect = computed(() => {
  const v = props.media?.info.video;
  if (!v) return 16 / 9;
  const [w, h] = displaySize(v);
  return w / h;
});

watch(
  strip,
  (url) => {
    stripCount.value = 0;
    if (!url) return;
    const img = new Image();
    img.onload = () => {
      // Cada fotograma de la tira mide 72 px de alto con la proporción del vídeo.
      const tileW = Math.round((72 * aspect.value) / 2) * 2;
      stripCount.value = Math.max(1, Math.round(img.naturalWidth / tileW));
    };
    img.src = url;
  },
  { immediate: true },
);

const filmHeight = computed(() => (showEmbeddedWave.value ? props.height - 16 : props.height) - 2);
const tiles = computed(() => {
  const m = props.media;
  if (!strip.value || !stripCount.value || !m?.info.duration || props.media?.kind !== "video") return [];
  const tileW = filmHeight.value * aspect.value;
  const [a, b] = visible.value;
  const first = Math.floor((a * props.zoom) / tileW);
  const last = Math.ceil((b * props.zoom) / tileW);
  const out: Array<{ left: number; index: number }> = [];
  for (let i = Math.max(0, first); i < last && out.length < 80; i++) {
    const rel = (i * tileW + tileW / 2) / props.zoom;
    const t = sourceAt(rel);
    const index = Math.min(stripCount.value - 1, Math.max(0, Math.floor((t / m.info.duration) * stripCount.value)));
    out.push({ left: i * tileW, index });
  }
  return out;
});
const tileStyle = computed(() => ({
  width: `${filmHeight.value * aspect.value}px`,
  height: `${filmHeight.value}px`,
  backgroundImage: strip.value ? `url("${strip.value}")` : undefined,
  backgroundSize: `${stripCount.value * filmHeight.value * aspect.value}px ${filmHeight.value}px`,
}));

const imageThumb = computed(() => (props.media?.kind === "image" && props.runtime?.thumbnail ? fileUrl(props.runtime.thumbnail) : null));

// --- Forma de onda del tramo visible ---
// Con curva de velocidad, en trozos: cada uno lineal, así la onda sigue la curva.
const wave = computed(() => {
  const [a, b] = visible.value;
  const n = props.clip.speedCurve && !props.clip.freeze ? Math.max(1, Math.min(24, Math.ceil(((b - a) * props.zoom) / 40))) : 1;
  return Array.from({ length: n }, (_, i) => {
    const [x0, x1] = [a + ((b - a) * i) / n, a + ((b - a) * (i + 1)) / n];
    return { left: x0 * props.zoom, width: Math.max(1, (x1 - x0) * props.zoom), start: sourceAt(x0), end: sourceAt(x1) };
  });
});
</script>

<template>
  <div
    class="clip"
    :class="[track.kind, { selected, offline, disabled: !clip.enabled, image: media?.kind === 'image', text: !!text, bg: !!fill, tiny: width < 28, 'drop-target': dropTarget }]"
    :style="{ width: `${width}px`, height: `${height}px` }"
    :data-clip-id="clip.id"
    role="button"
    :aria-label="`${label}, ${formatDuration(clip.duration / fps)}`"
    :aria-pressed="selected"
  >
    <div class="film" :style="{ height: `${filmHeight}px` }">
      <template v-if="track.kind === 'video'">
        <div v-for="t in tiles" :key="t.left" class="tile" :style="{ ...tileStyle, left: `${t.left}px`, backgroundPositionX: `${-t.index * filmHeight * aspect}px` }" />
        <div v-if="imageThumb" class="image-fill" :style="{ backgroundImage: `url('${imageThumb}')`, backgroundSize: `auto ${filmHeight}px` }" />
      </template>
      <template v-else-if="media && width > 4">
        <div v-for="(w, i) in wave" :key="i" class="wave" :style="{ left: `${w.left}px`, width: `${w.width}px` }">
          <WaveformCanvas :item="media" :ready="!!runtime?.waveform" :start="w.start" :end="w.end" color="rgba(255,255,255,0.78)" />
        </div>
      </template>
    </div>
    <div v-if="showEmbeddedWave && media" class="embedded">
      <div v-for="(w, i) in wave" :key="i" class="wave" :style="{ left: `${w.left}px`, width: `${w.width}px` }">
        <WaveformCanvas :item="media" :ready="!!runtime?.waveform" :start="w.start" :end="w.end" color="rgba(255,255,255,0.6)" />
      </div>
    </div>

    <div v-if="fill" class="bg-fill" :style="{ height: `${filmHeight}px`, background: fillCss(fill) }" />
    <div v-if="text" class="text-fill" :style="{ height: `${filmHeight}px` }">
      <span class="t-preview" :style="{ color: text.color }">{{ label }}</span>
    </div>
    <div class="label">
      <Type v-if="text" :size="11" class="ic" />
      <PaintBucket v-if="fill" :size="11" class="ic" />
      <span class="name">{{ label }}</span>
      <Snowflake v-if="clip.freeze" :size="11" class="ic" />
      <Activity v-if="clip.speedCurve && !clip.freeze" :size="11" class="ic" aria-label="Curva de velocidad" />
      <Gauge v-else-if="clip.speed !== 1 && !clip.freeze" :size="11" class="ic" />
      <span v-if="clip.speed !== 1 && !clip.freeze && !clip.speedCurve" class="badge-speed num">{{ String(Math.round(clip.speed * 100) / 100).replace('.', ',') }}×</span>
      <Sparkles v-if="styled" :size="11" class="ic" />
      <Link2 v-if="clip.linkId" :size="11" class="ic" />
      <VolumeX v-if="clip.muted || (track.kind === 'video' && clip.audioDetached && media?.info.audio)" :size="11" class="ic" />
      <EyeOff v-if="!clip.enabled" :size="11" class="ic" />
      <Unlink v-if="offline" :size="11" class="ic bad" />
    </div>
    <div v-if="keyMarks.length && width > 20" class="keys" aria-hidden="true">
      <span v-for="x in keyMarks" :key="x" class="kf" :style="{ left: `${x}px` }" />
    </div>
    <div class="handle left" data-handle="start" />
    <div class="handle right" data-handle="end" />
  </div>
</template>

<style scoped>
.clip {
  position: absolute;
  top: 1px;
  overflow: hidden;
  border-radius: 5px;
  background: color-mix(in oklab, var(--accent) 34%, #1d2233);
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
  cursor: grab;
  contain: strict;
}

.clip.audio {
  background: #1f5d4a;
}

.keys {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 3px;
  height: 8px;
  pointer-events: none;
}

.kf {
  position: absolute;
  top: 0;
  width: 7px;
  height: 7px;
  margin-left: -3.5px;
  background: #f2b53d;
  box-shadow: 0 0 0 1px rgb(0 0 0 / 0.55);
  transform: rotate(45deg);
}

.clip.image {
  background: #4f3a6e;
}

.clip.text {
  background: linear-gradient(180deg, #6a3d8f, #4b2b6b);
}

.clip.drop-target {
  box-shadow: inset 0 0 0 2px #ffd166, 0 0 0 2px rgb(255 209 102 / 0.4);
}

.bg-fill {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  opacity: 0.85;
  pointer-events: none;
}

.text-fill {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  display: flex;
  align-items: flex-end;
  padding: 0 8px 4px;
  overflow: hidden;
  pointer-events: none;
}

.t-preview {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 13px;
  font-weight: 700;
  opacity: 0.9;
  text-shadow: 0 1px 2px rgb(0 0 0 / 0.6);
}

.badge-speed {
  padding: 0 3px;
  border-radius: 3px;
  background: rgb(0 0 0 / 0.5);
  color: #fff;
  font-size: 10px;
  line-height: 14px;
}

.clip.selected {
  box-shadow: inset 0 0 0 2px #fff, 0 0 0 1px var(--accent);
  z-index: 2;
}

.clip.offline {
  background: repeating-linear-gradient(135deg, #5a1f24 0 8px, #4a1a1e 8px 16px);
}

.clip.disabled {
  opacity: 0.45;
  filter: grayscale(0.8);
}

.film {
  position: relative;
  overflow: hidden;
}

.tile {
  position: absolute;
  top: 0;
  background-repeat: no-repeat;
  opacity: 0.92;
}

.image-fill {
  position: absolute;
  inset: 0;
  background-repeat: repeat-x;
  opacity: 0.85;
}

.wave {
  position: absolute;
  top: 2px;
  bottom: 2px;
}

.embedded {
  position: relative;
  height: 15px;
  background: rgb(0 0 0 / 0.28);
  border-top: 1px solid rgb(0 0 0 / 0.3);
}

.embedded .wave {
  top: 1px;
  bottom: 1px;
}

.label {
  position: absolute;
  top: 3px;
  left: 4px;
  right: 4px;
  display: flex;
  align-items: center;
  gap: 4px;
  pointer-events: none;
}

.name {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 0 4px;
  border-radius: 3px;
  background: rgb(0 0 0 / 0.5);
  color: #fff;
  font-size: var(--fs-11);
  font-weight: var(--fw-medium);
  line-height: 16px;
}

.ic {
  flex: none;
  color: #fff;
  filter: drop-shadow(0 0 2px rgb(0 0 0 / 0.8));
}

.ic.bad {
  color: #ffb3b3;
}

.clip.tiny .label {
  display: none;
}

.handle {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 7px;
  cursor: ew-resize;
  z-index: 3;
}

.handle.left {
  left: 0;
}

.handle.right {
  right: 0;
}

.clip:hover .handle::after,
.clip.selected .handle::after {
  content: "";
  position: absolute;
  top: 25%;
  bottom: 25%;
  width: 3px;
  border-radius: 2px;
  background: rgb(255 255 255 / 0.85);
}

.handle.left::after {
  left: 2px;
}

.handle.right::after {
  right: 2px;
}

.clip.tiny .handle {
  width: 3px;
}
</style>
