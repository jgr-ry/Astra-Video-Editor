<script setup lang="ts">
import { computed } from "vue";
import { AudioLines, Film, Image as ImageIcon, Star, Unlink } from "@lucide/vue";
import type { MediaItem, MediaRuntime } from "@/lib/types";
import { fileUrl } from "@/lib/api";
import { formatDuration } from "@/lib/timecode";
import { codecName, formatBytes } from "@/lib/format";
import InlineRename from "./InlineRename.vue";

const props = defineProps<{ item: MediaItem; runtime: MediaRuntime | undefined; selected: boolean; previewing: boolean; renaming: boolean }>();
const emit = defineEmits<{ rename: [name: string]; cancelRename: [] }>();

const offline = computed(() => props.runtime && !props.runtime.online);
const thumb = computed(() => (props.runtime?.thumbnail ? fileUrl(props.runtime.thumbnail) : null));
const kindIcon = computed(() => (props.item.kind === "video" ? Film : props.item.kind === "audio" ? AudioLines : ImageIcon));
const format = computed(() => {
  const v = props.item.info.video;
  if (props.item.kind === "video" && v) return `${v.width} × ${v.height}, ${codecName(v.codec)}`;
  if (props.item.kind === "image" && v) return `${v.width} × ${v.height}`;
  return codecName(props.item.info.audio?.codec);
});
</script>

<template>
  <div class="row" :class="{ selected, previewing, offline }" role="option" :aria-selected="selected" :data-media-id="item.id">
    <span class="mini">
      <img v-if="thumb" :src="thumb" alt="" draggable="false" loading="lazy" />
      <component :is="kindIcon" v-else :size="14" />
    </span>
    <span class="name">
      <InlineRename v-if="renaming" :value="item.name" label="Nuevo nombre" @commit="(n) => emit('rename', n)" @cancel="emit('cancelRename')" />
      <template v-else>
        <span class="truncate">{{ item.name }}</span>
        <Star v-if="item.favorite" class="fav" :size="12" />
        <Unlink v-if="offline" class="off" :size="12" />
      </template>
    </span>
    <span class="col num faint">{{ formatDuration(item.info.duration) }}</span>
    <span class="col truncate faint">{{ format }}</span>
    <span class="col num faint">{{ formatBytes(item.fingerprint.size) }}</span>
  </div>
</template>

<style scoped>
.row {
  display: grid;
  grid-template-columns: 34px minmax(0, 1fr) 62px minmax(0, 0.9fr) 64px;
  align-items: center;
  gap: 10px;
  height: 32px;
  padding: 0 8px 0 4px;
  border-radius: 6px;
  font-size: var(--fs-12);
}

.row:hover {
  background: var(--hover);
}

.row.selected {
  background: var(--accent-soft);
}

.mini {
  display: grid;
  place-items: center;
  width: 34px;
  height: 22px;
  overflow: hidden;
  border-radius: 3px;
  background: var(--stage);
  color: var(--text-3);
}

.mini img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.name {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.fav {
  color: #ffd166;
  fill: currentColor;
  flex: none;
}

.off {
  color: var(--danger);
  flex: none;
}

.offline .name {
  color: var(--danger);
}

.col:nth-of-type(3),
.col:last-child {
  text-align: right;
}
</style>
