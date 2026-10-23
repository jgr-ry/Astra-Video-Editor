<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { drawWaveform, type Waveform } from "@/lib/waveform";
import { loadWaveform } from "@/lib/waveformCache";
import type { MediaItem } from "@/lib/types";

// Dibuja la forma de onda precalculada de un medio. `ready` indica que el
// núcleo ya la generó (si no, se muestra vacía hasta que esté).
const props = defineProps<{ item: MediaItem; ready: boolean; progress?: number | null; start?: number; end?: number; color?: string }>();
const emit = defineEmits<{ seek: [fraction: number] }>();

const canvas = ref<HTMLCanvasElement | null>(null);
const wave = shallowRef<Waveform | null>(null);
let observer: ResizeObserver | undefined;

function color(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#888";
}

function draw() {
  if (!canvas.value || !wave.value) return;
  drawWaveform(canvas.value, wave.value, props.color ?? color("--wave"), {
    progress: props.progress ?? undefined,
    progressColor: color("--accent"),
    start: props.start,
    end: props.end,
  });
}

async function load() {
  if (!props.ready) {
    wave.value = null;
    return;
  }
  try {
    wave.value = await loadWaveform(props.item);
    draw();
  } catch {
    wave.value = null;
  }
}

function click(e: MouseEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  emit("seek", Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)));
}

watch(() => [props.item.fingerprint.hash, props.ready], load);
watch(() => [props.progress, props.start, props.end, props.color], draw);

onMounted(() => {
  void load();
  observer = new ResizeObserver(draw);
  if (canvas.value) observer.observe(canvas.value);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
  <canvas ref="canvas" class="wave" :class="{ empty: !wave }" @click="click" />
</template>

<style scoped>
.wave {
  display: block;
  width: 100%;
  height: 100%;
}

.wave.empty {
  background: repeating-linear-gradient(90deg, var(--line) 0 2px, transparent 2px 6px) center / 100% 2px no-repeat;
}
</style>
