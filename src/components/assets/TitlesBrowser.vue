<script setup lang="ts">
import { Plus } from "@lucide/vue";
import { DEFAULT_TEXT, FILL_PRESETS, fillCss, TITLE_PRESETS } from "@/lib/look";
import { textPreview } from "@/lib/textPreviews";
import type { TextSpec } from "@/lib/types";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { startDrag } from "@/components/library/useMediaDrag";
import PreviewScene from "./PreviewScene.vue";

const tl = useTimeline();
const project = useProject();

const PREVIEW_H = 520; // se rasteriza grande: la miniatura lo amplía
const specOf = (p: (typeof TITLE_PRESETS)[number]): TextSpec => ({ ...DEFAULT_TEXT, ...p.text });

async function add(p: (typeof TITLE_PRESETS)[number]) {
  if (!project.isOpen) return;
  tl.monitor = "program";
  await tl.edit({ op: "addText", text: specOf(p), look: p.look, start: tl.playhead });
}

function drag(e: PointerEvent, p: (typeof TITLE_PRESETS)[number]) {
  if ((e.target as HTMLElement).closest("button.add")) return;
  startDrag(e, { type: "title", text: specOf(p), look: p.look }, p.label);
}

type FillPreset = (typeof FILL_PRESETS)[number];

async function addFill(p: FillPreset) {
  if (!project.isOpen) return;
  tl.monitor = "program";
  await tl.edit({ op: "addFill", fill: { ...p.fill }, start: tl.playhead });
}

function dragFill(e: PointerEvent, p: FillPreset) {
  if ((e.target as HTMLElement).closest("button.add")) return;
  startDrag(e, { type: "fill", fill: { ...p.fill }, label: p.label }, p.label);
}

/** Texto de la miniatura: con su estilo, ampliado para que se lea (a tamaño real queda
 *  diminuto en una miniatura) y en su sitio del cuadro, sin salirse por los lados. */
function textStyle(p: (typeof TITLE_PRESETS)[number]) {
  const prev = textPreview(specOf(p), PREVIEW_H, `preset-${p.id}`);
  if (!prev) return null;
  const natural = (prev.width / PREVIEW_H) * 100 * (9 / 16); // % del ancho del cuadro
  const w = Math.min(84, natural * 2.2);
  const half = w / 2 + 4;
  const x = Math.min(100 - half, Math.max(half, 50 + (p.look.transform?.x ?? 0) * 100));
  const y = Math.min(88, Math.max(12, 50 + (p.look.transform?.y ?? 0) * 100));
  return { url: prev.url, style: { left: `${x}%`, top: `${y}%`, width: `${w}%` } };
}
</script>

<template>
  <div class="titles">
    <p class="intro faint">Arrastra un título a la línea de tiempo o pulsa <kbd>+</kbd> para añadirlo en el cabezal. Después, escribe tu texto en el inspector.</p>
    <div class="grid">
      <div
        v-for="(p, i) in TITLE_PRESETS"
        :key="p.id"
        class="card"
        role="button"
        tabindex="0"
        :aria-label="`Título: ${p.label}`"
        @pointerdown="drag($event, p)"
        @dblclick="add(p)"
        @keydown.enter="add(p)"
      >
        <span class="stage">
          <PreviewScene :variant="i % 2 ? 'b' : 'a'" />
          <span class="shade" />
          <img v-if="textStyle(p)" :src="textStyle(p)!.url" alt="" draggable="false" class="t" :style="textStyle(p)!.style" />
          <button type="button" class="add" title="Añadir en el cabezal" aria-label="Añadir en el cabezal" @click.stop="add(p)"><Plus :size="14" :stroke-width="2.5" /></button>
        </span>
        <span class="name">{{ p.label }}</span>
      </div>
    </div>

    <h3 class="section">Fondos</h3>
    <p class="intro faint">Un color o un degradado que ocupa todo el cuadro. Se coloca en la pista de vídeo de abajo, detrás de todo; cambia sus colores en el inspector.</p>
    <div class="grid">
      <div
        v-for="p in FILL_PRESETS"
        :key="p.id"
        class="card"
        role="button"
        tabindex="0"
        :aria-label="`Fondo: ${p.label}`"
        @pointerdown="dragFill($event, p)"
        @dblclick="addFill(p)"
        @keydown.enter="addFill(p)"
      >
        <span class="stage" :style="{ background: fillCss(p.fill) }">
          <button type="button" class="add" title="Añadir en el cabezal" aria-label="Añadir en el cabezal" @click.stop="addFill(p)"><Plus :size="14" :stroke-width="2.5" /></button>
        </span>
        <span class="name">{{ p.label }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.titles {
  overflow-y: auto;
  padding: 12px;
}

.section {
  margin: 20px 0 6px;
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.intro {
  margin-bottom: 12px;
  font-size: var(--fs-12);
  line-height: 1.45;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 12px;
}

.card {
  display: grid;
  gap: 6px;
  border-radius: 8px;
  outline: none;
  cursor: grab;
}

.stage {
  position: relative;
  display: block;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 7px;
  background: #05060a;
  transition:
    transform var(--dur-fast),
    box-shadow var(--dur-fast);
}

.stage::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  pointer-events: none;
}

/* La escena, apagada para que el texto destaque como en un vídeo real. */
.shade {
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, rgb(0 0 0 / 0.25), rgb(0 0 0 / 0.45));
}

.card:hover .stage,
.card:focus-visible .stage {
  transform: translateY(-1px);
  box-shadow:
    0 0 0 2px var(--accent),
    0 6px 16px rgb(0 0 0 / 0.4);
}

.t {
  position: absolute;
  z-index: 1;
  max-width: 96%;
  transform: translate(-50%, -50%);
  pointer-events: none;
}

.add {
  position: absolute;
  z-index: 2;
  top: 5px;
  right: 5px;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: var(--accent);
  color: var(--on-accent);
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.45);
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.card:hover .add,
.add:focus-visible {
  opacity: 1;
}

.name {
  font-size: var(--fs-12);
  color: var(--text-2);
}
</style>
