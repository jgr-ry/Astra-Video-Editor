<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { transitionFrame } from "@/lib/look";
import type { TransitionKind } from "@/lib/types";

// Miniatura animada de una transición: dos planos (A → B) que se mezclan con
// las mismas fórmulas que la vista previa y la exportación. Se anima al pasar
// el ratón; en reposo muestra el punto medio.

const props = defineProps<{ kind: TransitionKind }>();
const p = ref(0.5);
let raf = 0;
let t0 = 0;

function loop(now: number) {
  if (!t0) t0 = now;
  const cycle = ((now - t0) / 1600) % 1.4;
  p.value = Math.min(1, Math.max(0, (cycle - 0.2) / 1));
  raf = requestAnimationFrame(loop);
}

function start() {
  t0 = 0;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}

function stop() {
  cancelAnimationFrame(raf);
  p.value = 0.5;
}

onBeforeUnmount(() => cancelAnimationFrame(raf));

const f = computed(() => transitionFrame(props.kind, p.value));
const out = computed(() => ({ opacity: f.value.outOpacity, transform: `translate(${f.value.outOffset[0] * 100}%, ${f.value.outOffset[1] * 100}%)` }));
const inn = computed(() => {
  const t = f.value;
  const [x0, y0, x1, y1] = t.inRect;
  let clipPath = `inset(${y0 * 100}% ${(1 - x1) * 100}% ${(1 - y1) * 100}% ${x0 * 100}%)`;
  if (t.inIris != null) clipPath = `circle(${t.inIris * 71}% at 50% 50%)`;
  return { opacity: t.inOpacity, transform: `translate(${t.inOffset[0] * 100}%, ${t.inOffset[1] * 100}%) scale(${t.inScale})`, clipPath };
});
const dip = computed(() => (f.value.dip ? { background: f.value.dip[0] ? "#fff" : "#000", opacity: f.value.dip[1] } : null));
</script>

<template>
  <span class="thumb" @pointerenter="start" @pointerleave="stop">
    <span class="plane a" :style="out"><span class="sun" /></span>
    <span v-if="dip" class="dip" :style="dip" />
    <span class="plane b" :style="inn"><span class="hill" /></span>
  </span>
</template>

<style scoped>
.thumb {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 6px;
  background: #000;
  box-shadow: inset 0 0 0 1px var(--line);
}

.plane,
.dip {
  position: absolute;
  inset: 0;
}

.a {
  background: linear-gradient(160deg, #f6a04d, #d9534f);
}

.b {
  background: linear-gradient(200deg, #5fb3e8, #2f5fb3);
}

.sun {
  position: absolute;
  left: 22%;
  top: 22%;
  width: 26%;
  aspect-ratio: 1;
  border-radius: 50%;
  background: #ffe08a;
}

.hill {
  position: absolute;
  left: -10%;
  right: -10%;
  bottom: -40%;
  height: 80%;
  border-radius: 50%;
  background: #2f8f5b;
}
</style>
