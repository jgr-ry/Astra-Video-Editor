<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { glowCss, polygonsPath, softMaskCss, transitionFrame, type TransitionFrame } from "@/lib/look";
import type { TransitionKind } from "@/lib/types";
import PreviewScene from "./PreviewScene.vue";

// Miniatura animada de una transición: dos planos (A → B) que se mezclan con las
// mismas fórmulas, filtros y recortes que el monitor y la exportación. Se anima al
// pasar el ratón (o siempre, con `autoplay`); en reposo muestra un instante que
// explica la transición. `a` y `b` pueden ser imágenes de los clips del usuario.

const props = withDefaults(defineProps<{ kind: TransitionKind; autoplay?: boolean; a?: string | null; b?: string | null; seconds?: number }>(), {
  autoplay: false,
  a: null,
  b: null,
  seconds: 1,
});
const uid = `tt-${Math.random().toString(36).slice(2, 9)}`;
/** Instante que se muestra en reposo: el centro, salvo donde el centro no dice nada
 *  (un volteo está de canto, un corte seco ya ha cambiado de plano…). */
const REST: Partial<Record<TransitionKind, number>> = { flipH: 0.3, flipV: 0.3, glitch: 0.42, stretch: 0.4, punchZoom: 0.4, shake: 0.4, star: 0.34, heart: 0.34, hexagon: 0.36, cross: 0.4, softIris: 0.45 };
const rest = () => REST[props.kind] ?? 0.5;
const p = ref(rest());
const playing = ref(false);
/** Avance del ciclo completo (A quieto → transición → B quieto), para la barra. */
const cycleP = ref(0);
let raf = 0;
let t0 = 0;

// Ciclo: 0,45 s del plano A, la transición y 0,6 s del plano B.
const HOLD_A = 0.45;
const HOLD_B = 0.6;
function loop(now: number) {
  if (!t0) t0 = now;
  const total = HOLD_A + props.seconds + HOLD_B;
  const t = ((now - t0) / 1000) % total;
  cycleP.value = t / total;
  p.value = Math.min(1, Math.max(0, (t - HOLD_A) / props.seconds));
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
  p.value = rest();
}
onMounted(() => props.autoplay && start());
watch(
  () => [props.kind, props.autoplay] as const,
  ([, auto]) => {
    if (auto) start();
    else stop();
  },
);
onBeforeUnmount(() => cancelAnimationFrame(raf));

// Tamaño real (para que desenfoques, luces y separación de colores sean los del monitor).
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

const f = computed(() => transitionFrame(props.kind, p.value, size.value.w / size.value.h));

/** Filtro SVG de un lado: desenfoque (también de movimiento) y separación de colores. */
interface SideFilter {
  id: string;
  blur: [number, number];
  rgb: number;
}
function sideFilter(which: "out" | "in", t: TransitionFrame): SideFilter | null {
  const { w, h } = size.value;
  const o = which === "out";
  const blur = o ? t.outBlur : t.inBlur;
  const [mx, my] = o ? t.outMotionBlur : t.inMotionBlur;
  const bx = Math.hypot(blur, mx) * h;
  const by = Math.hypot(blur, my) * h;
  const rgb = Math.round((o ? t.outRgbSplit : t.inRgbSplit) * w);
  if (bx < 0.05 && by < 0.05 && rgb === 0) return null;
  return { id: `${uid}-${which}`, blur: [bx, by], rgb };
}
const filters = computed(() => [sideFilter("out", f.value), sideFilter("in", f.value)].filter((x): x is SideFilter => !!x));

const transform = (t: TransitionFrame, which: "out" | "in") => {
  const o = which === "out";
  const off = o ? t.outOffset : t.inOffset;
  const st = o ? t.outStretch : t.inStretch;
  const sc = o ? t.outScale : t.inScale;
  return `translate(${off[0] * 100}%, ${off[1] * 100}%) rotate(${o ? t.outRotation : t.inRotation}deg) scale(${sc * st[0]}, ${sc * st[1]})`;
};
const out = computed(() => {
  const t = f.value;
  const filt = sideFilter("out", t);
  return { opacity: t.outOpacity, transform: transform(t, "out"), filter: filt ? `url(#${filt.id})` : undefined };
});
const glows = computed(() => f.value.glows.filter((g) => g.alpha > 0).map((g) => glowCss(g, size.value.w, size.value.h)));
const inn = computed(() => {
  const t = f.value;
  const { w, h } = size.value;
  const [x0, y0, x1, y1] = t.inRect;
  let clipPath: string | undefined = x0 || y0 || x1 !== 1 || y1 !== 1 ? `inset(${y0 * 100}% ${(1 - x1) * 100}% ${(1 - y1) * 100}% ${x0 * 100}%)` : undefined;
  if (t.inIris != null) clipPath = `circle(${(t.inIris * Math.hypot(w, h)) / 2}px at 50% 50%)`;
  if (t.inPolys) clipPath = `url(#${uid}-clip)`;
  const filt = sideFilter("in", t);
  const mask = t.inSoft ? softMaskCss(t.inSoft) : undefined;
  return { opacity: t.inOpacity, transform: transform(t, "in"), filter: filt ? `url(#${filt.id})` : undefined, clipPath, mask };
});
const polyPath = computed(() => (f.value.inPolys ? polygonsPath(f.value.inPolys) : null));
const dip = computed(() => (f.value.dip ? { background: f.value.dip[0] ? "#fff" : "#000", opacity: f.value.dip[1] } : null));
const flash = computed(() => (f.value.flash ? { background: f.value.flash[0] ? "#fff" : "#000", opacity: f.value.flash[1] } : null));
</script>

<template>
  <span ref="el" class="thumb" :class="{ playing }" @pointerenter="start" @pointerleave="stop">
    <span class="plane" :style="out"><PreviewScene variant="a" :src="a" /></span>
    <span v-if="dip" class="layer" :style="dip" />
    <span class="layer" :style="{ clipPath: inn.clipPath, maskImage: inn.mask, WebkitMaskImage: inn.mask }">
      <span class="plane" :style="{ opacity: inn.opacity, transform: inn.transform, filter: inn.filter }"><PreviewScene variant="b" :src="b" /></span>
    </span>
    <span v-if="flash" class="layer" :style="flash" />
    <span v-for="(g, i) in glows" :key="i" class="layer" :style="{ background: g, mixBlendMode: 'screen' }" />
    <span v-if="playing" class="progress" :style="{ transform: `scaleX(${cycleP})` }" />
    <svg class="defs" width="0" height="0" aria-hidden="true">
      <clipPath v-if="polyPath" :id="`${uid}-clip`" clipPathUnits="objectBoundingBox"><path :d="polyPath" /></clipPath>
      <filter v-for="fl in filters" :id="fl.id" :key="fl.id" color-interpolation-filters="sRGB" x="0" y="0" width="100%" height="100%">
        <feGaussianBlur v-if="fl.blur[0] > 0.05 || fl.blur[1] > 0.05" :stdDeviation="`${fl.blur[0]} ${fl.blur[1]}`" />
        <template v-if="fl.rgb">
          <feColorMatrix type="saturate" values="1" result="base" />
          <feColorMatrix in="base" type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" result="sr" />
          <feOffset in="sr" :dx="-fl.rgb" dy="0" result="r" />
          <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" result="g" />
          <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" result="sb" />
          <feOffset in="sb" :dx="fl.rgb" dy="0" result="b" />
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
  background: #05060a;
  isolation: isolate;
}

/* Borde interior por encima de las capas (no se tapa con los planos). */
.thumb::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  pointer-events: none;
  z-index: 3;
}

.plane,
.layer {
  position: absolute;
  inset: 0;
}

.plane {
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
