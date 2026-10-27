<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { glowCss, polygonsPath, transitionFrame, type TransitionFrame } from "@/lib/look";
import type { TransitionKind } from "@/lib/types";

// Miniatura animada de una transición: dos planos (A → B) que se mezclan con
// las mismas fórmulas que la vista previa y la exportación. Se anima al pasar
// el ratón; en reposo muestra el punto medio.

const props = defineProps<{ kind: TransitionKind }>();
const uid = `tt-${Math.random().toString(36).slice(2, 9)}`;
/** Instante que se muestra en reposo: el centro, salvo donde el centro no dice nada
 *  (un volteo está de canto, un corte seco ya ha cambiado de plano…). */
const REST: Partial<Record<TransitionKind, number>> = { flipH: 0.3, flipV: 0.3, glitch: 0.42, stretch: 0.4, punchZoom: 0.4, shake: 0.4, star: 0.34, heart: 0.34, hexagon: 0.36, cross: 0.4 };
const rest = () => REST[props.kind] ?? 0.5;
const p = ref(rest());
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
  p.value = rest();
}

onBeforeUnmount(() => cancelAnimationFrame(raf));

// La miniatura es 16:10; el desenfoque se expresa en fracción de su altura (~70 px).
const H = 70;
const W = 112;
const f = computed(() => transitionFrame(props.kind, p.value, 16 / 10));

/** Filtro CSS aproximado de un lado (la miniatura no necesita la exactitud del monitor). */
function cssFilter(blur: number, motion: [number, number], rgb: number): string | undefined {
  const parts: string[] = [];
  const b = Math.hypot(blur, Math.max(motion[0], motion[1]) * 0.6) * H;
  if (b > 0.05) parts.push(`blur(${b}px)`);
  if (rgb > 0) parts.push(`drop-shadow(${-rgb * W}px 0 rgba(255, 0, 0, 0.7)) drop-shadow(${rgb * W}px 0 rgba(0, 255, 255, 0.7))`);
  return parts.length ? parts.join(" ") : undefined;
}
const side = (t: TransitionFrame, which: "out" | "in") => {
  const o = which === "out";
  const off = o ? t.outOffset : t.inOffset;
  const st = o ? t.outStretch : t.inStretch;
  const sc = o ? t.outScale : t.inScale;
  return `translate(${off[0] * 100}%, ${off[1] * 100}%) rotate(${o ? t.outRotation : t.inRotation}deg) scale(${sc * st[0]}, ${sc * st[1]})`;
};
const out = computed(() => {
  const t = f.value;
  return {
    opacity: t.outOpacity,
    transform: side(t, "out"),
    filter: cssFilter(t.outBlur, t.outMotionBlur, t.outRgbSplit),
  };
});
const glows = computed(() => f.value.glows.filter((g) => g.alpha > 0).map((g) => glowCss(g, W, H)));
const inn = computed(() => {
  const t = f.value;
  const [x0, y0, x1, y1] = t.inRect;
  let clipPath = `inset(${y0 * 100}% ${(1 - x1) * 100}% ${(1 - y1) * 100}% ${x0 * 100}%)`;
  if (t.inIris != null) clipPath = `circle(${t.inIris * 71}% at 50% 50%)`;
  if (t.inPolys) clipPath = `url(#${uid})`;
  return {
    opacity: t.inOpacity,
    transform: side(t, "in"),
    filter: cssFilter(t.inBlur, t.inMotionBlur, t.inRgbSplit),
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
    <span v-for="(g, i) in glows" :key="i" class="dip" :style="{ background: g, mixBlendMode: 'screen' }" />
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
