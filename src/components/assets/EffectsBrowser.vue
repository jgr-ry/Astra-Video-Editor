<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { Search, Star, X } from "@lucide/vue";
import { ANIMATIONS, CLIP_EFFECTS, colorMatrix, EFFECTS, FILTERS, layoutPresets, matrixValues, NEUTRAL_COLOR } from "@/lib/look";
import { matches } from "@/lib/search";
import { mediaIdOf } from "@/lib/timeline";
import { fileUrl } from "@/lib/api";
import type { EffectKind, LookData } from "@/lib/types";
import MotionThumb from "./MotionThumb.vue";
import PreviewScene from "./PreviewScene.vue";
import PreviewHero from "./PreviewHero.vue";
import { useTimeline } from "@/stores/timeline";
import { useNotices } from "@/stores/notices";
import { useProject } from "@/stores/project";
import { useApp } from "@/stores/app";
import { startDrag } from "@/components/library/useMediaDrag";

// Filtros, efectos y animaciones: un clic los aplica a los clips de vídeo
// seleccionados; también se pueden arrastrar sobre un clip de la línea de tiempo.
// Arriba, una vista previa grande de lo que está bajo el ratón, con la imagen del
// clip seleccionado si la hay.

const tl = useTimeline();
const project = useProject();
const app = useApp();
const targets = computed(() => tl.selectedClips.filter((x) => x.track.kind === "video").map((x) => x.clip.id));
const query = ref("");

interface Item {
  id: string;
  label: string;
  patch: LookData;
  /** Cómo se ve en la miniatura. */
  swatch: {
    /** Filtro de color (SVG o CSS), viñeta y desenfoque. */
    filter?: string;
    vignette?: number;
    blur?: number;
    /** Composición: dónde queda el clip en el cuadro. */
    box?: { left: number; top: number; width: number; height: number };
    /** Animación: aspecto del clip de muestra (a 30 fps) y su duración en fotogramas. */
    look?: LookData;
    frames?: number;
    effect?: EffectKind;
  };
}

const filters = computed<Item[]>(() =>
  FILTERS.map((f) => ({
    id: `filter-${f.id}`,
    label: f.label,
    // Un filtro sustituye a los ajustes de color anteriores.
    patch: { color: { ...NEUTRAL_COLOR, ...f.color } },
    swatch: { filter: `url(#ef-${f.id})`, vignette: f.color.vignette, blur: f.color.blur },
  })),
);

const effects = computed<Item[]>(() =>
  EFFECTS.map((e) => ({ id: `effect-${e.id}`, label: e.label, patch: { color: e.color }, swatch: { filter: e.color.hue ? `hue-rotate(${e.color.hue}deg)` : undefined, vignette: e.color.vignette, blur: e.color.blur } })),
);

/** Efectos de vídeo que duran todo el clip (temblor, pulso…). */
const clipEffects = computed<Item[]>(() => [
  ...CLIP_EFFECTS.map<Item>((e) => ({ id: `fx-${e.kind}`, label: e.label, patch: { effect: { kind: e.kind, intensity: 0.8, speed: 1 } }, swatch: { effect: e.kind } })),
  { id: "fx-none", label: "Sin efecto", patch: { effect: null }, swatch: {} },
]);

const layouts = computed<Item[]>(() => {
  const st = project.project?.settings;
  return layoutPresets(st ? st.width / st.height : 16 / 9).map((p) => ({ id: `layout-${p.id}`, label: p.label, patch: p.patch, swatch: { box: p.box } }));
});

const sec = (s: number) => Math.round(s * tl.fps);
/** Animaciones de entrada o de salida (una por tipo). */
const motions = (side: "in" | "out") =>
  ANIMATIONS.filter((a) => a.kind !== "none" && a.kind !== "kenBurns").map<Item>((a) => ({
    id: `${side}-${a.kind}`,
    label: a.label,
    patch: side === "in" ? { animIn: { kind: a.kind, frames: sec(0.6) } } : { animOut: { kind: a.kind, frames: sec(0.6) } },
    swatch: { look: side === "in" ? { animIn: { kind: a.kind, frames: 30 } } : { animOut: { kind: a.kind, frames: 30 } }, frames: 30 },
  }));
const animIn = computed(() => motions("in"));
const animOut = computed(() => motions("out"));

const combined = computed<Item[]>(() => {
  const both = (inKind: string, inS: number, outKind: string | null, outS: number, label: string, id: string): Item => {
    const look = (fps: number): LookData => ({
      animIn: { kind: inKind as never, frames: Math.round(inS * fps) },
      ...(outKind ? { animOut: { kind: outKind as never, frames: Math.round(outS * fps) } } : {}),
    });
    return { id, label, patch: { ...look(tl.fps), ...(outKind ? {} : { animOut: { kind: "none", frames: 0 } }) }, swatch: { look: look(30), frames: 54 } };
  };
  return [
    both("fade", 0.5, "fade", 0.5, "Aparecer y desaparecer", "combo-fade"),
    both("slideLeft", 0.6, "slideRight", 0.6, "Entrar y salir deslizando", "combo-slide"),
    both("zoom", 0.5, "fade", 0.4, "Zoom de entrada", "combo-zoom"),
    both("bounce", 0.6, "zoom", 0.5, "Rebote y zoom", "combo-bounce"),
    { id: "combo-kenburns", label: "Ken Burns", patch: { animIn: { kind: "kenBurns", frames: sec(1) } }, swatch: { look: { animIn: { kind: "kenBurns", frames: 30 } }, frames: 90 } },
    { id: "combo-none", label: "Sin animación", patch: { animIn: { kind: "none", frames: 0 }, animOut: { kind: "none", frames: 0 } }, swatch: {} },
  ];
});

async function apply(item: Item) {
  if (!targets.value.length) {
    useNotices().push({ level: "info", title: "Selecciona un clip", detail: "Elige un clip de vídeo, imagen o texto en la línea de tiempo, o arrastra el efecto encima de él." });
    return;
  }
  await tl.updateLook(targets.value, item.patch, item.label);
}

function drag(e: PointerEvent, item: Item) {
  if ((e.target as HTMLElement).closest(".fav")) return;
  startDrag(e, { type: "effect", label: item.label, patch: item.patch }, item.label);
}

const favId = (it: Item) => `effect:${it.id}`;
const sections = computed(() => {
  const all = [
    { title: "Filtros", items: filters.value },
    { title: "Efectos de vídeo", items: clipEffects.value },
    { title: "Animaciones de entrada", items: animIn.value },
    { title: "Animaciones de salida", items: animOut.value },
    { title: "Animaciones combinadas", items: combined.value },
    { title: "Efectos de color", items: effects.value },
    { title: "Composición", items: layouts.value },
  ].map((s) => ({ title: s.title, items: s.items.filter((it) => matches(query.value, it.label, s.title)) }));
  const favs = all.flatMap((s) => s.items).filter((it) => app.isFavorite(favId(it)));
  return [...(favs.length ? [{ title: "Favoritos", items: favs }] : []), ...all.filter((s) => s.items.length)];
});

// --- Vista previa grande ---
const hovered = ref<{ item: Item; section: string } | null>(null);

// Al pasar por un filtro, un efecto o una composición, el monitor lo muestra ya en los
// clips seleccionados (sin aplicarlo: al salir vuelve a como estaba).
let previewing = false;
function enter(it: Item, section: string) {
  hovered.value = { item: it, section };
  const instant = !it.swatch.look && !it.id.startsWith("combo-");
  if (instant && targets.value.length) {
    tl.previewLook(targets.value, it.patch);
    previewing = true;
  } else leave();
}
function leave() {
  if (previewing) tl.lookPreview = null;
  previewing = false;
}
const shown = computed(() => hovered.value ?? { item: clipEffects.value[3]!, section: "Efectos de vídeo" });
/** Imagen del clip seleccionado (si es de un medio con miniatura). */
const clipImage = computed(() => {
  const c = tl.selectedClips.find((x) => x.track.kind === "video")?.clip;
  const t = c ? project.runtime[mediaIdOf(c)]?.thumbnail : null;
  return t ? fileUrl(t) : null;
});
const moving = (it: Item) => !!it.swatch.look || !!it.swatch.effect;
onBeforeUnmount(leave);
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
    <PreviewHero :title="shown.item.label" :meta="shown.section" :source="clipImage ? 'clips' : 'sample'">
      <MotionThumb
        v-if="moving(shown.item)"
        :look="shown.item.swatch.look ?? null"
        :frames="shown.item.swatch.frames ?? 30"
        :effect="shown.item.swatch.effect ?? null"
        :autoplay="!app.settings.reduceMotion"
        :src="clipImage"
      />
      <span v-else class="swatch big" :class="{ layout: !!shown.item.swatch.box }">
        <span
          class="scene"
          :style="
            shown.item.swatch.box
              ? { left: `${shown.item.swatch.box.left * 100}%`, top: `${shown.item.swatch.box.top * 100}%`, width: `${shown.item.swatch.box.width * 100}%`, height: `${shown.item.swatch.box.height * 100}%` }
              : { filter: [shown.item.swatch.filter, shown.item.swatch.blur ? `blur(${shown.item.swatch.blur * 400}px)` : ''].filter(Boolean).join(' ') || undefined }
          "
        >
          <PreviewScene variant="a" :src="clipImage" />
        </span>
        <span v-if="shown.item.swatch.vignette" class="vig" :style="{ background: `radial-gradient(ellipse farthest-corner, transparent 50%, rgba(0,0,0,${shown.item.swatch.vignette}) 100%)` }" />
      </span>
    </PreviewHero>
    <label class="search">
      <Search :size="14" class="faint" />
      <input v-model="query" type="search" placeholder="Buscar filtros, efectos y animaciones" aria-label="Buscar efectos" />
      <button v-if="query" type="button" class="clear" aria-label="Borrar la búsqueda" @click="query = ''"><X :size="13" /></button>
    </label>
    <p v-if="!sections.length" class="intro faint">Nada coincide con «{{ query }}».</p>
    <p v-else class="intro faint">{{ targets.length ? `Se aplicará a ${targets.length === 1 ? "el clip seleccionado" : `${targets.length} clips`}.` : "Selecciona un clip o arrastra un efecto encima de él." }}</p>
    <section v-for="sct in sections" :key="sct.title" class="group">
      <h3>{{ sct.title }}</h3>
      <div class="grid">
        <button
          v-for="it in sct.items"
          :key="it.id"
          type="button"
          class="card"
          :class="{ shown: shown.item.id === it.id }"
          :aria-label="`${sct.title}: ${it.label}`"
          @pointerenter="enter(it, sct.title)"
          @pointerleave="leave"
          @focus="enter(it, sct.title)"
          @blur="leave"
          @pointerdown="drag($event, it)"
          @click="apply(it)"
        >
          <span class="wrap">
            <MotionThumb v-if="moving(it)" :look="it.swatch.look ?? null" :frames="it.swatch.frames ?? 30" :effect="it.swatch.effect ?? null" />
            <span v-else-if="it.swatch.box" class="swatch layout">
              <span
                class="scene"
                :style="{ left: `${it.swatch.box.left * 100}%`, top: `${it.swatch.box.top * 100}%`, width: `${it.swatch.box.width * 100}%`, height: `${it.swatch.box.height * 100}%` }"
              >
                <PreviewScene variant="a" />
              </span>
            </span>
            <span v-else class="swatch" :class="{ none: !it.swatch.filter && !it.swatch.blur && !it.swatch.vignette && it.id.endsWith('none') }">
              <span class="scene" :style="{ filter: [it.swatch.filter, it.swatch.blur ? `blur(${it.swatch.blur * 400}px)` : ''].filter(Boolean).join(' ') || undefined }">
                <PreviewScene variant="a" />
              </span>
              <span v-if="it.swatch.vignette" class="vig" :style="{ background: `radial-gradient(ellipse farthest-corner, transparent 50%, rgba(0,0,0,${it.swatch.vignette}) 100%)` }" />
            </span>
            <span
              class="fav"
              role="button"
              tabindex="0"
              :class="{ on: app.isFavorite(favId(it)) }"
              :aria-pressed="app.isFavorite(favId(it))"
              :aria-label="app.isFavorite(favId(it)) ? `Quitar ${it.label} de favoritos` : `Añadir ${it.label} a favoritos`"
              @click.stop="app.toggleFavorite(favId(it))"
              @keydown.enter.stop.prevent="app.toggleFavorite(favId(it))"
            >
              <Star :size="12" :stroke-width="2.2" />
            </span>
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

.search {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  margin: 2px 0 6px;
  padding: 0 8px;
  border: 1px solid var(--line-strong);
  border-radius: var(--r-control);
  background: var(--stage);
}

.search:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font-size: var(--fs-12);
}

.search input::-webkit-search-cancel-button {
  display: none;
}

.clear {
  display: grid;
  place-items: center;
  padding: 2px;
  border: 0;
  background: none;
  color: var(--text-3);
  cursor: pointer;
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
  gap: 12px 10px;
}

.card {
  display: grid;
  gap: 6px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-11);
  text-align: left;
  cursor: grab;
  outline: none;
}

.wrap {
  position: relative;
  display: block;
  border-radius: 7px;
  transition:
    transform var(--dur-fast),
    box-shadow var(--dur-fast);
}

.card:hover .wrap,
.card:focus-visible .wrap {
  transform: translateY(-1px);
  box-shadow:
    0 0 0 2px var(--accent),
    0 6px 16px rgb(0 0 0 / 0.4);
}

.card.shown:not(:hover) .wrap {
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 70%, transparent);
}

.swatch {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 7px;
  background: #05060a;
}

.swatch::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  pointer-events: none;
}

.swatch.big {
  aspect-ratio: 16 / 9;
  border-radius: 9px;
}

/* «Sin efecto» / «Sin animación»: la escena apagada. */
.swatch.none .scene {
  opacity: 0.35;
  filter: grayscale(1);
}

.scene,
.vig {
  position: absolute;
  inset: 0;
}

.scene {
  overflow: hidden;
}

/* Composición: el clip sobre el resto del cuadro, más oscuro. */
.swatch.layout {
  background: radial-gradient(ellipse at 50% 40%, #1d2230 0%, #0b0d13 75%);
}

.swatch.layout .scene {
  inset: auto;
  border-radius: 2px;
  box-shadow: 0 0 0 1px rgb(255 255 255 / 0.55);
}

.fav {
  position: absolute;
  top: 5px;
  left: 5px;
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  background: rgb(0 0 0 / 0.5);
  color: #fff;
  opacity: 0;
  backdrop-filter: blur(4px);
  transition: opacity var(--dur-fast);
  z-index: 5;
  cursor: pointer;
}

.fav.on {
  opacity: 1;
  color: #ffc94d;
}

.fav.on :deep(svg) {
  fill: currentColor;
}

.card:hover .fav,
.fav:focus-visible {
  opacity: 1;
}

.name {
  display: -webkit-box;
  overflow: hidden;
  line-height: 1.3;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.card:hover .name,
.card.shown .name {
  color: var(--text);
}

@media (prefers-reduced-motion: reduce) {
  .wrap {
    transition: none;
  }
}
</style>
