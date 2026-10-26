<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { animate, lookOf } from "@/lib/look";
import type { AnimKind } from "@/lib/types";

// Miniatura animada de una animación de entrada o de salida, con la misma fórmula
// que el monitor y la exportación. Se anima al pasar el ratón; en reposo muestra
// un instante intermedio.

const props = defineProps<{ kind: AnimKind; side: "in" | "out" }>();

const N = 30; // fotogramas de la animación de muestra
const H = 62; // alto aproximado de la miniatura, en px (para el desenfoque)
const W = 99;
const t = ref(0.55);
let raf = 0;
let t0 = 0;

function loop(now: number) {
  if (!t0) t0 = now;
  const cycle = ((now - t0) / 1300) % 1.5;
  t.value = Math.min(1, Math.max(0, (cycle - 0.15) / 1));
  raf = requestAnimationFrame(loop);
}
function start() {
  t0 = 0;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}
function stop() {
  cancelAnimationFrame(raf);
  t.value = 0.55;
}
onBeforeUnmount(() => cancelAnimationFrame(raf));

const style = computed(() => {
  // Clip de N fotogramas con la animación ocupándolo entero: la entrada avanza de
  // invisible a en su sitio y la salida, de en su sitio a invisible.
  const look = lookOf(props.side === "in" ? { animIn: { kind: props.kind, frames: N } } : { animOut: { kind: props.kind, frames: N } });
  const st = animate(t.value * N - 0.5, N, look);
  const blur = Math.hypot(st.blur, Math.max(st.motionBlur[0], st.motionBlur[1]) * 0.6) * H;
  const filter = [blur > 0.05 ? `blur(${blur}px)` : "", st.rgbSplit > 0 ? `drop-shadow(${-st.rgbSplit * W}px 0 rgba(255,0,0,.7)) drop-shadow(${st.rgbSplit * W}px 0 rgba(0,255,255,.7))` : ""]
    .filter(Boolean)
    .join(" ");
  return {
    opacity: Math.max(0, Math.min(1, st.opacity)),
    transform: `translate(${st.dx * 100}%, ${st.dy * 100}%) rotate(${st.rotation}deg) scale(${st.scale * st.stretch[0]}, ${st.scale * st.stretch[1]})`,
    filter: filter || undefined,
  };
});
</script>

<template>
  <span class="thumb" @pointerenter="start" @pointerleave="stop">
    <span class="plane" :style="style"><span class="sun" /><span class="hill" /></span>
  </span>
</template>

<style scoped>
.thumb {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 6px;
  background: #11141c;
  box-shadow: inset 0 0 0 1px var(--line);
}

.plane {
  position: absolute;
  inset: 0;
  overflow: hidden;
  background: linear-gradient(180deg, #6fb7ef 0%, #f3c78a 70%);
}

.sun {
  position: absolute;
  left: 58%;
  top: 18%;
  width: 22%;
  aspect-ratio: 1;
  border-radius: 50%;
  background: #ffd36b;
}

.hill {
  position: absolute;
  left: -20%;
  right: -20%;
  bottom: -45%;
  height: 85%;
  border-radius: 50%;
  background: linear-gradient(#3f9a62, #276b45);
}
</style>
