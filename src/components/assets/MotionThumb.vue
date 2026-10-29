<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { animate, applyEffect, lookOf, type AnimatedState } from "@/lib/look";
import type { EffectKind, LookData } from "@/lib/types";
import PreviewScene from "./PreviewScene.vue";

// Miniatura animada de una animación de entrada o de salida o de un efecto continuo,
// con las mismas fórmulas que el monitor y la exportación. Se mueve al pasar el ratón
// (o siempre, con `autoplay`); en reposo muestra un instante que la explica. `src`
// puede ser una imagen del clip seleccionado.

const props = withDefaults(
  defineProps<{ look?: LookData | null; frames?: number; effect?: EffectKind | null; autoplay?: boolean; src?: string | null }>(),
  { look: null, frames: 30, effect: null, autoplay: false, src: null },
);
const uid = `mt-${Math.random().toString(36).slice(2, 9)}`;

const EFFECT_REST: Partial<Record<EffectKind, number>> = { glitch: 0.05, zoomPulse: 0.02, heartbeat: 0.09, blurPulse: 0.6, flicker: 0.3, float: 0.6, swing: 0.5, rgbPulse: 0.2, shake: 0.37 };
const restT = () => (props.effect ? (EFFECT_REST[props.effect] ?? 0.3) : 0.55);
/** Animación: avance 0–1 dentro del ciclo; efecto: segundos. */
const t = ref(restT());
const playing = ref(false);
const cycleP = ref(0);
let raf = 0;
let t0 = 0;

// Ciclo de una animación: el clip de muestra (a 30 fps) y 0,6 s de pausa.
const anim = () => props.frames / 30;
const PAUSE = 0.6;
const EFFECT_LOOP = 2.5;
function loop(now: number) {
  if (!t0) t0 = now;
  const s = (now - t0) / 1000;
  if (props.effect) {
    t.value = s % EFFECT_LOOP;
    cycleP.value = t.value / EFFECT_LOOP;
  } else {
    const c = s % (anim() + PAUSE);
    cycleP.value = c / (anim() + PAUSE);
    t.value = Math.min(1, c / anim());
  }
  raf = requestAnimationFrame(loop);
}
function start() {
  t0 = 0;
  playing.value = true;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}
function stop() {
  if (props.autoplay) return;
  cancelAnimationFrame(raf);
  playing.value = false;
  t.value = restT();
}
onMounted(() => props.autoplay && start());
watch(
  () => [JSON.stringify(props.look), props.effect, props.autoplay] as const,
  () => {
    if (props.autoplay) start();
    else stop();
  },
);
onBeforeUnmount(() => cancelAnimationFrame(raf));

const el = ref<HTMLElement | null>(null);
const size = ref({ w: 112, h: 70 });
let ro: ResizeObserver | null = null;
onMounted(() => {
  if (!el.value || typeof ResizeObserver === "undefined") return;
  ro = new ResizeObserver(([e]) => {
    const r = e!.contentRect;
    if (r.width > 0 && r.height > 0) size.value = { w: r.width, h: r.height };
  });
  ro.observe(el.value);
});
onBeforeUnmount(() => ro?.disconnect());

const state = computed<AnimatedState>(() => {
  if (props.effect) {
    const st: AnimatedState = { opacity: 1, dx: 0, dy: 0, scale: 1, rotation: 0, blur: 0, motionBlur: [0, 0], stretch: [1, 1], rgbSplit: 0 };
    applyEffect(st, { kind: props.effect, intensity: 1, speed: 1 }, t.value);
    return st;
  }
  // Clip de muestra de `frames` fotogramas con el aspecto dado (animaciones y fundidos).
  const n = props.frames;
  return animate(Math.min(n - 1, t.value * n), n, lookOf(props.look ?? undefined));
});
const filter = computed(() => {
  const st = state.value;
  const { w, h } = size.value;
  const bx = Math.hypot(st.blur, st.motionBlur[0]) * h;
  const by = Math.hypot(st.blur, st.motionBlur[1]) * h;
  const rgb = Math.round(st.rgbSplit * w);
  return bx < 0.05 && by < 0.05 && rgb === 0 ? null : { blur: [bx, by] as [number, number], rgb };
});
const style = computed(() => {
  const st = state.value;
  return {
    opacity: Math.max(0, Math.min(1, st.opacity)),
    transform: `translate(${st.dx * 100}%, ${st.dy * 100}%) rotate(${st.rotation}deg) scale(${st.scale * st.stretch[0]}, ${st.scale * st.stretch[1]})`,
    filter: filter.value ? `url(#${uid})` : undefined,
  };
});
</script>

<template>
  <span ref="el" class="thumb" :class="{ playing }" @pointerenter="start" @pointerleave="stop">
    <span class="plane" :style="style"><PreviewScene variant="a" :src="src" /></span>
    <span v-if="playing" class="progress" :style="{ transform: `scaleX(${cycleP})` }" />
    <svg class="defs" width="0" height="0" aria-hidden="true">
      <filter v-if="filter" :id="uid" color-interpolation-filters="sRGB" x="0" y="0" width="100%" height="100%">
        <feGaussianBlur v-if="filter.blur[0] > 0.05 || filter.blur[1] > 0.05" :stdDeviation="`${filter.blur[0]} ${filter.blur[1]}`" />
        <template v-if="filter.rgb">
          <feColorMatrix type="saturate" values="1" result="base" />
          <feColorMatrix in="base" type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" result="sr" />
          <feOffset in="sr" :dx="-filter.rgb" dy="0" result="r" />
          <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" result="g" />
          <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" result="sb" />
          <feOffset in="sb" :dx="filter.rgb" dy="0" result="b" />
          <feComposite in="r" in2="g" operator="arithmetic" k1="-1" k2="1" k3="1" k4="0" result="rg" />
          <feComposite in="rg" in2="b" operator="arithmetic" k1="-1" k2="1" k3="1" k4="0" />
        </template>
      </filter>
    </svg>
  </span>
</template>

<style scoped>
.thumb {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 7px;
  /* Fondo de «mesa de montaje»: se ve el plano moverse sobre él. */
  background:
    radial-gradient(ellipse at 50% 40%, #1d2230 0%, #0b0d13 75%);
  isolation: isolate;
}

.thumb::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  pointer-events: none;
  z-index: 3;
}

.plane {
  position: absolute;
  inset: 0;
  overflow: hidden;
}

.progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 2px;
  background: var(--accent);
  transform-origin: left center;
  z-index: 4;
}

.defs {
  position: absolute;
  width: 0;
  height: 0;
}
</style>
