<script setup lang="ts">
import { ref } from "vue";

// Divisor arrastrable entre paneles. Emite el desplazamiento acumulado desde
// el inicio del arrastre para que el padre aplique límites sin deriva.
const props = defineProps<{ direction: "col" | "row"; label: string }>();
const emit = defineEmits<{ start: []; drag: [delta: number]; reset: []; nudge: [delta: number] }>();

const dragging = ref(false);
let origin = 0;

function down(e: PointerEvent) {
  if (e.button !== 0) return;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  dragging.value = true;
  origin = props.direction === "col" ? e.clientX : e.clientY;
  emit("start");
}

function move(e: PointerEvent) {
  if (!dragging.value) return;
  emit("drag", (props.direction === "col" ? e.clientX : e.clientY) - origin);
}

function up(e: PointerEvent) {
  dragging.value = false;
  (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
}

function key(e: KeyboardEvent) {
  const step = e.shiftKey ? 40 : 10;
  const less = props.direction === "col" ? "ArrowLeft" : "ArrowUp";
  const more = props.direction === "col" ? "ArrowRight" : "ArrowDown";
  if (e.key === less) emit("nudge", -step);
  else if (e.key === more) emit("nudge", step);
  else if (e.key === "Enter") emit("reset");
  else return;
  e.preventDefault();
}
</script>

<template>
  <div
    class="splitter"
    :class="[direction, { dragging }]"
    role="separator"
    tabindex="0"
    :aria-orientation="direction === 'col' ? 'vertical' : 'horizontal'"
    :aria-label="label"
    :title="`${label} (doble clic para restablecer)`"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="up"
    @pointercancel="up"
    @dblclick="emit('reset')"
    @keydown="key"
  />
</template>

<style scoped>
.splitter {
  position: relative;
  z-index: 5;
  touch-action: none;
}

.splitter.col {
  cursor: col-resize;
}

.splitter.row {
  cursor: row-resize;
}

/* Línea visible solo al pasar o arrastrar */
.splitter::after {
  content: "";
  position: absolute;
  border-radius: 2px;
  background: var(--accent);
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.splitter.col::after {
  top: 30%;
  bottom: 30%;
  left: 2px;
  width: 2px;
}

.splitter.row::after {
  left: 30%;
  right: 30%;
  top: 2px;
  height: 2px;
}

.splitter:hover::after,
.splitter.dragging::after,
.splitter:focus-visible::after {
  opacity: 0.8;
}

.splitter:focus-visible {
  outline: none;
}
</style>
