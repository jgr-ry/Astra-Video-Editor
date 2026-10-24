<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { polygonsPath, transitionFrame } from "@/lib/look";
import type { TransitionKind } from "@/lib/types";

// Miniatura animada de una transición: dos planos (A → B) que se mezclan con
// las mismas fórmulas que la vista previa y la exportación. Se anima al pasar
// el ratón; en reposo muestra el punto medio.

const props = defineProps<{ kind: TransitionKind }>();
const uid = `tt-${Math.random().toString(36).slice(2, 9)}`;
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

// La miniatura es 16:10; el desenfoque se expresa en fracción de su altura (~70 px).
const H = 70;
const f = computed(() => transitionFrame(props.kind, p.value, 16 / 10));
const out = computed(() => {
  const t = f.value;
  return {
    opacity: t.outOpacity,
    transform: `translate(${t.outOffset[0] * 100}%, ${t.outOffset[1] * 100}%) rotate(${t.outRotation}deg) scale(${t.outScale})`,
    filter: t.outBlur > 0 ? `blur(${t.outBlur * H}px)` : undefined,
  };
});
const inn = computed(() => {
  const t = f.value;
  const [x0, y0, x1, y1] = t.inRect;
  let clipPath = `inset(${y0 * 100}% ${(1 - x1) * 100}% ${(1 - y1) * 100}% ${x0 * 100}%)`;
  if (t.inIris != null) clipPath = `circle(${t.inIris * 71}% at 50% 50%)`;
  if (t.inPolys) clipPath = `url(#${uid})`;
  return {
    opacity: t.inOpacity,
    transform: `translate(${t.inOffset[0] * 100}%, ${t.inOffset[1] * 100}%) rotate(${t.inRotation}deg) scale(${t.inScale})`,
    filter: t.inBlur > 0 ? `blur(${t.inBlur * H}px)` : undefined,
    clipPath,
  };
});
const polyPath = computed(() => (f.value.inPolys ? polygonsPath(f.value.inPolys) : null));
const dip = computed(() => (f.value.dip ? { background: f.value.dip[0] ? "#fff" : "#000", opacity: f.value.dip[1] } : null));
const flash = computed(() => (f.value.flash ? { background: f.value.flash[0] ? "#fff" : "#000", opacity: f.value.flash[1] } : null));
</script>

<template>
  <span class="thumb" @pointerenter="start" @pointerleave="stop">
    <span class="plane a" :style="out"><span class="sun" /></span>
    <span v-if="dip" class="dip" :style="dip" />
    <span class="clip" :style="{ clipPath: inn.clipPath }">
      <span class="plane b" :style="{ opacity: inn.opacity, transform: inn.transform, filter: inn.filter }"><span class="hill" /></span>
    </span>
    <span v-if="flash" class="dip" :style="flash" />
    <svg v-if="polyPath" class="defs" width="0" height="0" aria-hidden="true">
      <clipPath :id="uid" clipPathUnits="objectBoundingBox"><path :d="polyPath" /></clipPath>
    </svg>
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
.dip,
.clip {
  position: absolute;
  inset: 0;
}

.defs {
  position: absolute;
  width: 0;
  height: 0;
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
