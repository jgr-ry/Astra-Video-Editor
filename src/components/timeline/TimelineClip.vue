<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { EyeOff, Link2, Unlink, VolumeX } from "@lucide/vue";
import type { Clip, MediaItem, MediaRuntime, Track } from "@/lib/types";
import { fileUrl } from "@/lib/api";
import { formatDuration } from "@/lib/timecode";
import { displaySize } from "@/lib/format";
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
}>();

const width = computed(() => Math.max(2, props.clip.duration * props.zoom));
const offline = computed(() => props.runtime && !props.runtime.online);
const isAudioTrack = computed(() => props.track.kind === "audio");
const showEmbeddedWave = computed(
  () => !isAudioTrack.value && props.media?.kind === "video" && !!props.media.info.audio && !props.clip.audioDetached && props.height >= 50,
);
const label = computed(() => props.media?.name ?? "Medio eliminado");

/** Tramo visible del clip, en fotogramas relativos a su inicio. */
const visible = computed<[number, number]>(() => {
  const a = Math.max(0, props.view[0] - props.clip.start);
  const b = Math.min(props.clip.duration, props.view[1] - props.clip.start);
  return [Math.max(0, a), Math.max(a, b)];
});

const sourceAt = (rel: number) => props.clip.sourceInUs / 1e6 + (rel / props.fps) * props.clip.speed;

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
const wave = computed(() => {
  const [a, b] = visible.value;
  return { left: a * props.zoom, width: Math.max(1, (b - a) * props.zoom), start: sourceAt(a), end: sourceAt(b) };
});
</script>

<template>
  <div
    class="clip"
    :class="[track.kind, { selected, offline, disabled: !clip.enabled, image: media?.kind === 'image', tiny: width < 28 }]"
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
      <div v-else-if="media && width > 4" class="wave" :style="{ left: `${wave.left}px`, width: `${wave.width}px` }">
        <WaveformCanvas :item="media" :ready="!!runtime?.waveform" :start="wave.start" :end="wave.end" color="rgba(255,255,255,0.78)" />
      </div>
    </div>
    <div v-if="showEmbeddedWave && media" class="embedded">
      <div class="wave" :style="{ left: `${wave.left}px`, width: `${wave.width}px` }">
        <WaveformCanvas :item="media" :ready="!!runtime?.waveform" :start="wave.start" :end="wave.end" color="rgba(255,255,255,0.6)" />
      </div>
    </div>

    <div class="label">
      <span class="name">{{ label }}</span>
      <Link2 v-if="clip.linkId" :size="11" class="ic" />
      <VolumeX v-if="clip.muted || (track.kind === 'video' && clip.audioDetached && media?.info.audio)" :size="11" class="ic" />
      <EyeOff v-if="!clip.enabled" :size="11" class="ic" />
      <Unlink v-if="offline" :size="11" class="ic bad" />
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

.clip.image {
  background: #4f3a6e;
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
