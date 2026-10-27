<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { applyEffect, type AnimatedState } from "@/lib/look";
import type { EffectKind } from "@/lib/types";

// Miniatura de un efecto de vídeo continuo, con la misma fórmula que el monitor y la
// exportación. Se mueve al pasar el ratón; en reposo muestra un instante en el que se
// nota el efecto.

const props = defineProps<{ kind: EffectKind }>();

const H = 62; // alto aproximado de la miniatura, en px (para el desenfoque)
const W = 99;
const REST: Partial<Record<EffectKind, number>> = { glitch: 0.05, zoomPulse: 0.02, heartbeat: 0.09, blurPulse: 0.6, flicker: 0.3, float: 0.6, swing: 0.5, rgbPulse: 0.2, shake: 0.37 };
const t = ref(REST[props.kind] ?? 0.3);
let raf = 0;
let t0 = 0;

function loop(now: number) {
  if (!t0) t0 = now;
  t.value = (now - t0) / 1000;
  raf = requestAnimationFrame(loop);
}
function start() {
  t0 = 0;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}
function stop() {
  cancelAnimationFrame(raf);
  t.value = REST[props.kind] ?? 0.3;
}
onBeforeUnmount(() => cancelAnimationFrame(raf));

const style = computed(() => {
  const st: AnimatedState = { opacity: 1, dx: 0, dy: 0, scale: 1, rotation: 0, blur: 0, motionBlur: [0, 0], stretch: [1, 1], rgbSplit: 0 };
  applyEffect(st, { kind: props.kind, intensity: 1, speed: 1 }, t.value);
  const filter = [st.blur > 0.0005 ? `blur(${st.blur * H}px)` : "", st.rgbSplit > 0 ? `drop-shadow(${-st.rgbSplit * W}px 0 rgba(255,0,0,.7)) drop-shadow(${st.rgbSplit * W}px 0 rgba(0,255,255,.7))` : ""]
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
