<script setup lang="ts">
import { computed } from "vue";
import { AudioLines, Film, Image as ImageIcon, LoaderCircle, Plus, Star, Unlink } from "@lucide/vue";
import type { MediaItem, MediaRuntime } from "@/lib/types";
import { fileUrl } from "@/lib/api";
import { formatDuration } from "@/lib/timecode";
import { useJobs } from "@/stores/jobs";
import WaveformCanvas from "@/components/common/WaveformCanvas.vue";
import InlineRename from "./InlineRename.vue";

const props = defineProps<{
  item: MediaItem;
  runtime: MediaRuntime | undefined;
  selected: boolean;
  previewing: boolean;
  renaming: boolean;
}>();
const emit = defineEmits<{ rename: [name: string]; cancelRename: []; add: [] }>();

const jobs = useJobs();
const proxyJob = computed(() => jobs.forMedia(props.item.id, "proxy"));
const offline = computed(() => props.runtime && !props.runtime.online);
const thumb = computed(() => (props.runtime?.thumbnail ? fileUrl(props.runtime.thumbnail) : null));
const kindIcon = computed(() => (props.item.kind === "video" ? Film : props.item.kind === "audio" ? AudioLines : ImageIcon));
</script>

<template>
  <div
    class="card"
    :class="{ selected, previewing, offline }"
    role="option"
    :aria-selected="selected"
    :title="item.name"
    :data-media-id="item.id"
  >
    <div class="thumb">
      <img v-if="thumb && item.kind !== 'audio'" :src="thumb" alt="" draggable="false" loading="lazy" decoding="async" />
      <div v-else-if="item.kind === 'audio'" class="audio">
        <WaveformCanvas :item="item" :ready="!!runtime?.waveform" />
      </div>
      <div v-else class="placeholder">
        <component :is="kindIcon" :size="22" />
      </div>

      <span v-if="item.favorite" class="fav" aria-label="Favorito"><Star :size="12" /></span>
      <span v-if="item.info.duration" class="dur num">{{ formatDuration(item.info.duration) }}</span>
      <span class="kind"><component :is="kindIcon" :size="12" /></span>

      <button
        v-if="!offline"
        type="button"
        class="add"
        title="Añadir a la línea de tiempo en el cabezal"
        aria-label="Añadir a la línea de tiempo"
        @pointerdown.stop
        @click.stop="emit('add')"
      >
        <Plus :size="14" :stroke-width="2.5" />
      </button>
      <div v-if="offline" class="offline-veil">
        <Unlink :size="18" />
        <span>Archivo no encontrado</span>
      </div>
      <div v-if="proxyJob" class="proxy-bar" :title="`Creando proxy: ${Math.round((proxyJob.progress ?? 0) * 100)} %`">
        <div :style="{ width: `${(proxyJob.progress ?? 0) * 100}%` }" />
      </div>
      <LoaderCircle v-if="!thumb && !offline && item.kind !== 'audio' && jobs.forMedia(item.id, 'thumbnail')" class="spin" :size="14" />
    </div>
    <div class="name">
      <InlineRename v-if="renaming" :value="item.name" label="Nuevo nombre" @commit="(n) => emit('rename', n)" @cancel="emit('cancelRename')" />
      <span v-else class="truncate">{{ item.name }}</span>
    </div>
  </div>
</template>

<style scoped>
.card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  gap: 6px;
  padding: 5px;
  border-radius: 8px;
  outline: none;
}

.card:hover {
  background: var(--hover);
}

.card.selected {
  background: var(--accent-soft);
}

.thumb {
  position: relative;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 6px;
  background: var(--stage);
  box-shadow: inset 0 0 0 1px var(--line);
}

.card.selected .thumb {
  box-shadow: 0 0 0 2px var(--accent);
}

.card.previewing:not(.selected) .thumb {
  box-shadow: 0 0 0 1px var(--accent);
}

img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.audio {
  position: absolute;
  inset: 18% 8%;
}

.placeholder {
  display: grid;
  place-items: center;
  height: 100%;
  color: var(--text-3);
}

.dur,
.kind,
.fav {
  position: absolute;
  display: inline-flex;
  align-items: center;
  height: 18px;
  padding: 0 5px;
  border-radius: 4px;
  background: rgb(0 0 0 / 0.62);
  color: #fff;
  font-size: var(--fs-11);
  font-weight: var(--fw-medium);
}

.dur {
  right: 5px;
  bottom: 5px;
}

.kind {
  left: 5px;
  bottom: 5px;
  padding: 0 4px;
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.card:hover .kind {
  opacity: 1;
}

.fav {
  top: 5px;
  left: 5px;
  padding: 0 4px;
  color: #ffd166;
}

.fav svg {
  fill: currentColor;
}

.add {
  position: absolute;
  top: 5px;
  right: 5px;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: var(--accent);
  color: var(--on-accent);
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.45);
  opacity: 0;
  transform: scale(0.85);
  transition: opacity var(--dur-fast), transform var(--dur-fast);
}

.card:hover .add,
.add:focus-visible {
  opacity: 1;
  transform: scale(1);
}

.add:hover {
  background: var(--accent-hover);
}

.offline-veil {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 4px;
  background: rgb(30 8 8 / 0.72);
  color: #ffb3b3;
  font-size: var(--fs-11);
  font-weight: var(--fw-medium);
}

.proxy-bar {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 3px;
  background: rgb(0 0 0 / 0.5);
}

.proxy-bar > div {
  height: 100%;
  background: var(--accent);
  transition: width 200ms;
}

.spin {
  position: absolute;
  top: 6px;
  left: 6px;
  color: var(--text-3);
  animation: spin 0.9s linear infinite;
}

.name {
  height: 22px;
  display: flex;
  align-items: center;
  padding: 0 2px;
  font-size: var(--fs-12);
  color: var(--text);
}

.offline .name {
  color: var(--danger);
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
