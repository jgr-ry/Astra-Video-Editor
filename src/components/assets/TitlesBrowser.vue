<script setup lang="ts">
import { Plus } from "@lucide/vue";
import { DEFAULT_TEXT, TITLE_PRESETS } from "@/lib/look";
import { textPreview } from "@/lib/textPreviews";
import type { TextSpec } from "@/lib/types";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { startDrag } from "@/components/library/useMediaDrag";

const tl = useTimeline();
const project = useProject();

const PREVIEW_H = 240;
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

/** Posición aproximada del texto en la miniatura según su desplazamiento. */
const pos = (p: (typeof TITLE_PRESETS)[number]) => ({
  left: `${50 + (p.look.transform?.x ?? 0) * 100}%`,
  top: `${50 + (p.look.transform?.y ?? 0) * 100}%`,
});
</script>

<template>
  <div class="titles">
    <p class="intro faint">Arrastra un título a la línea de tiempo o pulsa <kbd>+</kbd> para añadirlo en el cabezal. Después, escribe tu texto en el inspector.</p>
    <div class="grid">
      <div
        v-for="p in TITLE_PRESETS"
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
          <img
            v-if="textPreview(specOf(p), PREVIEW_H, `preset-${p.id}`)"
            :src="textPreview(specOf(p), PREVIEW_H, `preset-${p.id}`)!.url"
            alt=""
            draggable="false"
            class="t"
            :style="{
              ...pos(p),
              width: `${(textPreview(specOf(p), PREVIEW_H, `preset-${p.id}`)!.width / PREVIEW_H) * 100 * (9 / 16)}%`,
            }"
          />
          <button type="button" class="add" title="Añadir en el cabezal" aria-label="Añadir en el cabezal" @click.stop="add(p)"><Plus :size="14" :stroke-width="2.5" /></button>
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
  border-radius: 6px;
  background: radial-gradient(circle at 30% 20%, #3b4a6b, #151a26 70%);
  box-shadow: inset 0 0 0 1px var(--line);
}

.card:hover .stage,
.card:focus-visible .stage {
  box-shadow: 0 0 0 2px var(--accent);
}

.t {
  position: absolute;
  max-width: 96%;
  transform: translate(-50%, -50%);
  pointer-events: none;
}

.add {
  position: absolute;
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
