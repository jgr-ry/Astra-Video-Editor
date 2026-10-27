<script setup lang="ts">
import { computed } from "vue";
import { ANIMATIONS, CLIP_EFFECTS, colorMatrix, EFFECTS, FILTERS, layoutPresets, matrixValues, NEUTRAL_COLOR } from "@/lib/look";
import type { AnimKind, EffectKind, LookData } from "@/lib/types";
import AnimationThumb from "./AnimationThumb.vue";
import EffectThumb from "./EffectThumb.vue";
import { useTimeline } from "@/stores/timeline";
import { useNotices } from "@/stores/notices";
import { useProject } from "@/stores/project";
import { startDrag } from "@/components/library/useMediaDrag";

// Filtros, efectos y animaciones: un clic los aplica a los clips de vídeo
// seleccionados; también se pueden arrastrar sobre un clip de la línea de tiempo.

const tl = useTimeline();
const targets = computed(() => tl.selectedClips.filter((x) => x.track.kind === "video").map((x) => x.clip.id));

interface Item {
  id: string;
  label: string;
  patch: LookData;
  swatch: { filter?: string; vignette?: number; blur?: number; anim?: string; box?: { left: number; top: number; width: number; height: number }; motion?: { kind: AnimKind; side: "in" | "out" }; effect?: EffectKind };
}

const filters = computed<Item[]>(() =>
  FILTERS.map((f) => ({
    id: f.id,
    label: f.label,
    // Un filtro sustituye a los ajustes de color anteriores.
    patch: { color: { ...NEUTRAL_COLOR, ...f.color } },
    swatch: { filter: `url(#ef-${f.id})`, vignette: f.color.vignette, blur: f.color.blur },
  })),
);

const effects = computed<Item[]>(() =>
  EFFECTS.map((e) => ({ id: e.id, label: e.label, patch: { color: e.color }, swatch: { filter: e.color.hue ? `hue-rotate(${e.color.hue}deg)` : undefined, vignette: e.color.vignette, blur: e.color.blur } })),
);

/** Efectos de vídeo que duran todo el clip (temblor, pulso…), con su miniatura animada. */
const clipEffects = computed<Item[]>(() => [
  ...CLIP_EFFECTS.map<Item>((e) => ({ id: `fx-${e.kind}`, label: e.label, patch: { effect: { kind: e.kind, intensity: 0.8, speed: 1 } }, swatch: { effect: e.kind } })),
  { id: "fx-none", label: "Sin efecto", patch: { effect: null }, swatch: {} },
]);

const project = useProject();
const layouts = computed<Item[]>(() => {
  const st = project.project?.settings;
  return layoutPresets(st ? st.width / st.height : 16 / 9).map((p) => ({ id: p.id, label: p.label, patch: p.patch, swatch: { box: p.box } }));
});

const sec = (s: number) => Math.round(s * tl.fps);
/** Animaciones de entrada o de salida (una por tipo), con su miniatura animada. */
const motions = (side: "in" | "out") =>
  ANIMATIONS.filter((a) => a.kind !== "none" && a.kind !== "kenBurns").map<Item>((a) => ({
    id: `${side}-${a.kind}`,
    label: a.label,
    patch: side === "in" ? { animIn: { kind: a.kind, frames: sec(0.6) } } : { animOut: { kind: a.kind, frames: sec(0.6) } },
    swatch: { motion: { kind: a.kind, side } },
  }));
const animIn = computed(() => motions("in"));
const animOut = computed(() => motions("out"));

const animations = computed<Item[]>(() => [
  { id: "fade", label: "Aparecer y desaparecer", patch: { animIn: { kind: "fade", frames: sec(0.5) }, animOut: { kind: "fade", frames: sec(0.5) } }, swatch: { anim: "fade" } },
  { id: "slide-l", label: "Entrar desde la izquierda", patch: { animIn: { kind: "slideLeft", frames: sec(0.6) } }, swatch: { anim: "slide-l" } },
  { id: "slide-r", label: "Entrar desde la derecha", patch: { animIn: { kind: "slideRight", frames: sec(0.6) } }, swatch: { anim: "slide-r" } },
  { id: "slide-u", label: "Entrar desde arriba", patch: { animIn: { kind: "slideUp", frames: sec(0.6) } }, swatch: { anim: "slide-u" } },
  { id: "zoom", label: "Zoom de entrada", patch: { animIn: { kind: "zoom", frames: sec(0.5) }, animOut: { kind: "fade", frames: sec(0.4) } }, swatch: { anim: "zoom" } },
  { id: "kenburns", label: "Ken Burns", patch: { animIn: { kind: "kenBurns", frames: sec(1) } }, swatch: { anim: "kenburns" } },
  { id: "none", label: "Sin animación", patch: { animIn: { kind: "none", frames: 0 }, animOut: { kind: "none", frames: 0 } }, swatch: {} },
]);

async function apply(item: Item) {
  if (!targets.value.length) {
    useNotices().push({ level: "info", title: "Selecciona un clip", detail: "Elige un clip de vídeo, imagen o texto en la línea de tiempo, o arrastra el efecto encima de él." });
    return;
  }
  await tl.updateLook(targets.value, item.patch, item.label);
}

function drag(e: PointerEvent, item: Item) {
  startDrag(e, { type: "effect", label: item.label, patch: item.patch }, item.label);
}

const sections = computed(() => [
  { title: "Filtros", items: filters.value },
  { title: "Efectos", items: effects.value },
  { title: "Efectos de vídeo", items: clipEffects.value },
  { title: "Animaciones de entrada", items: animIn.value },
  { title: "Animaciones de salida", items: animOut.value },
  { title: "Animaciones combinadas", items: animations.value },
  { title: "Composición", items: layouts.value },
]);
</script>

<template>
  <div class="effects">
    <svg width="0" height="0" class="defs" aria-hidden="true">
      <defs>
        <filter v-for="f in FILTERS" :id="`ef-${f.id}`" :key="f.id" color-interpolation-filters="sRGB">
          <feColorMatrix type="matrix" :values="matrixValues(colorMatrix({ ...NEUTRAL_COLOR, ...f.color }))" />
        </filter>
      </defs>
    </svg>
    <p class="intro faint">{{ targets.length ? `Se aplicará a ${targets.length === 1 ? "el clip seleccionado" : `${targets.length} clips`}.` : "Selecciona un clip o arrastra un efecto encima de él." }}</p>
    <section v-for="sct in sections" :key="sct.title" class="group">
      <h3>{{ sct.title }}</h3>
      <div class="grid">
        <button
          v-for="it in sct.items"
          :key="it.id"
          type="button"
          class="card"
          :aria-label="`${sct.title}: ${it.label}`"
          @pointerdown="drag($event, it)"
          @click="apply(it)"
        >
          <AnimationThumb v-if="it.swatch.motion" :kind="it.swatch.motion.kind" :side="it.swatch.motion.side" />
          <EffectThumb v-else-if="it.swatch.effect" :kind="it.swatch.effect" />
          <span v-else-if="it.swatch.box" class="swatch layout">
            <span
              class="scene"
              :style="{ left: `${it.swatch.box.left * 100}%`, top: `${it.swatch.box.top * 100}%`, width: `${it.swatch.box.width * 100}%`, height: `${it.swatch.box.height * 100}%` }"
            >
              <span class="sun" />
              <span class="hill" />
            </span>
          </span>
          <span v-else class="swatch" :class="it.swatch.anim ? `anim-${it.swatch.anim}` : ''">
            <span class="scene" :style="{ filter: [it.swatch.filter, it.swatch.blur ? `blur(${it.swatch.blur * 400}px)` : ''].filter(Boolean).join(' ') || undefined }">
              <span class="sun" />
              <span class="hill" />
            </span>
            <span v-if="it.swatch.vignette" class="vig" :style="{ background: `radial-gradient(ellipse farthest-corner, transparent 50%, rgba(0,0,0,${it.swatch.vignette}) 100%)` }" />
          </span>
          <span class="name">{{ it.label }}</span>
        </button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.defs {
  position: absolute;
}

.effects {
  overflow-y: auto;
  padding: 12px;
}

.intro {
  font-size: var(--fs-12);
  line-height: 1.45;
}

.group {
  display: grid;
  gap: 8px;
  padding: 10px 0;
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
  gap: 10px;
}

.card {
  display: grid;
  gap: 5px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-11);
  text-align: left;
  cursor: grab;
}

.swatch {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 6px;
  box-shadow: inset 0 0 0 1px var(--line);
}

.card:hover .swatch,
.card:focus-visible .swatch {
  box-shadow: 0 0 0 2px var(--accent);
}

.scene,
.vig {
  position: absolute;
  inset: 0;
}

.scene {
  overflow: hidden;
  background: linear-gradient(180deg, #6fb7ef 0%, #f3c78a 70%);
}

/* Composición: el clip (la escena) sobre el resto del cuadro, más oscuro. */
.swatch.layout {
  background: #252b38;
}

.swatch.layout .scene {
  inset: auto;
  box-shadow: 0 0 0 1px rgb(255 255 255 / 0.5);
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

.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Animaciones de muestra al pasar el ratón. */
.card:hover .anim-fade .scene {
  animation: a-fade 1.4s infinite;
}

.card:hover .anim-slide-l .scene {
  animation: a-slide-l 1.4s infinite;
}

.card:hover .anim-slide-r .scene {
  animation: a-slide-r 1.4s infinite;
}

.card:hover .anim-slide-u .scene {
  animation: a-slide-u 1.4s infinite;
}

.card:hover .anim-zoom .scene {
  animation: a-zoom 1.4s infinite;
}

.card:hover .anim-kenburns .scene {
  animation: a-ken 2.4s infinite linear;
}

@keyframes a-fade {
  0% {
    opacity: 0;
  }
  40%,
  100% {
    opacity: 1;
  }
}

@keyframes a-slide-l {
  0% {
    transform: translateX(-100%);
  }
  45%,
  100% {
    transform: none;
  }
}

@keyframes a-slide-r {
  0% {
    transform: translateX(100%);
  }
  45%,
  100% {
    transform: none;
  }
}

@keyframes a-slide-u {
  0% {
    transform: translateY(-100%);
  }
  45%,
  100% {
    transform: none;
  }
}

@keyframes a-zoom {
  0% {
    transform: scale(0.6);
    opacity: 0;
  }
  40%,
  100% {
    transform: none;
    opacity: 1;
  }
}

@keyframes a-ken {
  from {
    transform: scale(1);
  }
  to {
    transform: scale(1.12);
  }
}

@media (prefers-reduced-motion: reduce) {
  .card:hover .scene {
    animation: none !important;
  }
}
</style>
