<script setup lang="ts">
import { computed, ref } from "vue";
import { formatTimecode } from "@/lib/timecode";
import type { Rational } from "@/lib/types";

// Barra de posición. Arrastrar busca en tiempo real; el globo muestra el
// código de tiempo bajo el puntero.
const props = defineProps<{ current: number; duration: number; rate: Rational; disabled?: boolean }>();
const emit = defineEmits<{ seek: [seconds: number]; scrubStart: []; scrubEnd: [] }>();

const track = ref<HTMLElement | null>(null);
const hoverX = ref<number | null>(null);
const dragging = ref(false);

const fraction = computed(() => (props.duration > 0 ? Math.min(1, props.current / props.duration) : 0));
const hoverTime = computed(() => {
  if (hoverX.value == null || !track.value) return null;
  return (hoverX.value / track.value.clientWidth) * props.duration;
});

function timeAt(e: PointerEvent): number {
  const r = track.value!.getBoundingClientRect();
  return (Math.min(r.width, Math.max(0, e.clientX - r.left)) / r.width) * props.duration;
}

function down(e: PointerEvent) {
  if (props.disabled || e.button !== 0) return;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  dragging.value = true;
  emit("scrubStart");
  emit("seek", timeAt(e));
}

function move(e: PointerEvent) {
  const r = track.value!.getBoundingClientRect();
  hoverX.value = Math.min(r.width, Math.max(0, e.clientX - r.left));
  if (dragging.value) emit("seek", timeAt(e));
}

function up(e: PointerEvent) {
  if (!dragging.value) return;
  dragging.value = false;
  (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
  emit("scrubEnd");
}
</script>

<template>
  <div
    ref="track"
    class="scrubber"
    :class="{ disabled, dragging }"
    role="slider"
    tabindex="-1"
    aria-label="Posición de reproducción"
    :aria-valuemin="0"
    :aria-valuemax="Math.round(duration)"
    :aria-valuenow="Math.round(current)"
    :aria-valuetext="formatTimecode(current, rate)"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="up"
    @pointercancel="up"
    @pointerleave="hoverX = null"
  >
    <div class="rail">
      <div class="fill" :style="{ width: `${fraction * 100}%` }" />
    </div>
    <div class="head" :style="{ left: `${fraction * 100}%` }" />
    <div v-if="hoverTime != null && !disabled" class="tip num" :style="{ left: `${hoverX}px` }">
      {{ formatTimecode(hoverTime, rate) }}
    </div>
  </div>
</template>

<style scoped>
.scrubber {
  position: relative;
  height: 22px;
  cursor: pointer;
  touch-action: none;
}

.scrubber.disabled {
  cursor: default;
  opacity: 0.4;
}

.rail {
  position: absolute;
  left: 0;
  right: 0;
  top: 50%;
  height: 4px;
  margin-top: -2px;
  border-radius: 2px;
  background: var(--line-strong);
  overflow: hidden;
  transition: height var(--dur-fast), margin var(--dur-fast);
}

.scrubber:hover .rail,
.scrubber.dragging .rail {
  height: 6px;
  margin-top: -3px;
}

.fill {
  height: 100%;
  background: var(--accent);
}

.head {
  position: absolute;
  top: 50%;
  width: 12px;
  height: 12px;
  margin: -6px 0 0 -6px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 4px rgb(0 0 0 / 0.5);
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.scrubber:hover .head,
.scrubber.dragging .head {
  opacity: 1;
}

.tip {
  position: absolute;
  bottom: 100%;
  transform: translateX(-50%);
  margin-bottom: 4px;
  padding: 2px 6px;
  border-radius: 4px;
  background: var(--raised);
  box-shadow: var(--shadow-pop);
  color: var(--text);
  font-size: var(--fs-11);
  white-space: nowrap;
  pointer-events: none;
}
</style>
