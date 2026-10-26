<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { AlignCenter, AlignLeft, AlignRight, Bold, Italic } from "@lucide/vue";
import type { Clip, RevealKind, TextSpec } from "@/lib/types";
import { FONTS, REVEALS } from "@/lib/look";
import { textOf } from "@/lib/timeline";
import { useTimeline } from "@/stores/timeline";
import SliderField from "./SliderField.vue";

const props = defineProps<{ clip: Clip }>();
const tl = useTimeline();

const spec = computed(() => textOf(props.clip)!);

async function update(patch: Partial<TextSpec>) {
  await tl.edit({ op: "updateText", clipId: props.clip.id, patch }, { select: false });
}

// El contenido se aplica al dejar de escribir (cada pausa es un paso de deshacer).
const draft = ref(spec.value.content);
let timer = 0;
watch(
  () => spec.value.content,
  (c) => {
    if (!timer) draft.value = c;
  },
);
watch(
  () => props.clip.id,
  () => {
    flush();
    draft.value = spec.value.content;
  },
);
function onType() {
  window.clearTimeout(timer);
  timer = window.setTimeout(flush, 450);
}
function flush() {
  window.clearTimeout(timer);
  timer = 0;
  if (draft.value !== spec.value.content) void update({ content: draft.value });
}
onBeforeUnmount(flush);

// --- Aparición ---
const reveal = computed(() => spec.value.reveal ?? { kind: "none" as RevealKind, frames: 0 });
function setReveal(kind: RevealKind) {
  const frames = kind === "none" ? 0 : reveal.value.frames || Math.round(tl.fps * 1.5);
  void update({ reveal: { kind, frames } });
}
const maxReveal = computed(() => Math.max(0.2, props.clip.duration / tl.fps));
</script>

<template>
  <div class="text-panel">
    <section class="group">
      <h3>Texto</h3>
      <textarea
        v-model="draft"
        class="input content"
        rows="3"
        maxlength="2000"
        aria-label="Contenido del texto"
        placeholder="Escribe el texto"
        @input="onType"
        @blur="flush"
        @keydown.stop
      />
      <div class="row">
        <span class="row-label">Fuente</span>
        <select class="select" :value="spec.font" aria-label="Fuente" @change="update({ font: ($event.target as HTMLSelectElement).value })">
          <option v-for="f in FONTS" :key="f" :value="f" :style="{ fontFamily: f }">{{ f }}</option>
        </select>
      </div>
      <div class="row">
        <span class="row-label">Estilo</span>
        <div class="tools">
          <button type="button" class="icon-btn" :aria-pressed="spec.bold" title="Negrita" aria-label="Negrita" @click="update({ bold: !spec.bold })"><Bold /></button>
          <button type="button" class="icon-btn" :aria-pressed="spec.italic" title="Cursiva" aria-label="Cursiva" @click="update({ italic: !spec.italic })"><Italic /></button>
          <span class="sep" />
          <button type="button" class="icon-btn" :aria-pressed="spec.align === 'left'" title="Alinear a la izquierda" aria-label="Alinear a la izquierda" @click="update({ align: 'left' })"><AlignLeft /></button>
          <button type="button" class="icon-btn" :aria-pressed="spec.align === 'center'" title="Centrar" aria-label="Centrar" @click="update({ align: 'center' })"><AlignCenter /></button>
          <button type="button" class="icon-btn" :aria-pressed="spec.align === 'right'" title="Alinear a la derecha" aria-label="Alinear a la derecha" @click="update({ align: 'right' })"><AlignRight /></button>
          <input type="color" class="swatch" :value="spec.color" title="Color del texto" aria-label="Color del texto" @change="update({ color: ($event.target as HTMLInputElement).value })" />
        </div>
      </div>
      <SliderField
        label="Tamaño"
        :model-value="spec.size"
        :min="0.02"
        :max="0.4"
        :step="0.002"
        :neutral="0.09"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        :decimals="1"
        unit=" %"
        @commit="(v) => update({ size: v })"
      />
      <SliderField label="Interlineado" :model-value="spec.lineHeight" :min="0.7" :max="2.5" :step="0.05" :neutral="1.15" :decimals="2" @commit="(v) => update({ lineHeight: v })" />
      <SliderField
        label="Espaciado"
        :model-value="spec.letterSpacing"
        :min="-0.1"
        :max="0.5"
        :step="0.005"
        :neutral="0"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @commit="(v) => update({ letterSpacing: v })"
      />
    </section>

    <section class="group">
      <h3>Aparición</h3>
      <div class="row">
        <span class="row-label">Cómo</span>
        <select class="select" aria-label="Aparición del texto" :value="reveal.kind" @change="setReveal(($event.target as HTMLSelectElement).value as RevealKind)">
          <option v-for="r in REVEALS" :key="r.kind" :value="r.kind">{{ r.label }}</option>
        </select>
      </div>
      <SliderField
        v-if="reveal.kind !== 'none'"
        label="Duración"
        :model-value="reveal.frames / tl.fps"
        :min="0.1"
        :max="maxReveal"
        :step="0.05"
        :decimals="1"
        unit=" s"
        @commit="(v) => update({ reveal: { kind: reveal.kind, frames: Math.max(1, Math.round(v * tl.fps)) } })"
      />
    </section>

    <section class="group">
      <h3>Contorno, sombra y fondo</h3>
      <div class="row">
        <span class="row-label">Contorno</span>
        <div class="inline">
          <input type="color" class="swatch" :value="spec.outlineColor" title="Color del contorno" aria-label="Color del contorno" @change="update({ outlineColor: ($event.target as HTMLInputElement).value })" />
        </div>
      </div>
      <SliderField
        label="Grosor"
        :model-value="spec.outline"
        :min="0"
        :max="0.15"
        :step="0.002"
        :neutral="0"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        :decimals="1"
        unit=" %"
        @commit="(v) => update({ outline: v })"
      />
      <label class="row toggle">
        <span class="row-label">Sombra</span>
        <span class="inline">
          <input type="checkbox" class="switch" :checked="spec.shadow" @change="update({ shadow: ($event.target as HTMLInputElement).checked })" />
          <input type="color" class="swatch" :value="spec.shadowColor" :disabled="!spec.shadow" title="Color de la sombra" aria-label="Color de la sombra" @change="update({ shadowColor: ($event.target as HTMLInputElement).value })" />
        </span>
      </label>
      <label class="row toggle">
        <span class="row-label">Fondo</span>
        <span class="inline">
          <input type="checkbox" class="switch" :checked="spec.background" @change="update({ background: ($event.target as HTMLInputElement).checked })" />
          <input
            type="color"
            class="swatch"
            :value="spec.backgroundColor"
            :disabled="!spec.background"
            title="Color del fondo"
            aria-label="Color del fondo"
            @change="update({ backgroundColor: ($event.target as HTMLInputElement).value })"
          />
        </span>
      </label>
      <SliderField
        v-if="spec.background"
        label="Opacidad"
        :model-value="spec.backgroundOpacity"
        :min="0"
        :max="1"
        :step="0.01"
        :neutral="0.6"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @commit="(v) => update({ backgroundOpacity: v })"
      />
    </section>
  </div>
</template>

<style scoped>
.group {
  display: grid;
  gap: 8px;
  padding: 12px 14px;
  border-top: 1px solid var(--line);
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.content {
  width: 100%;
  min-height: 64px;
  padding: 8px 10px;
  resize: vertical;
  font: inherit;
  font-size: var(--fs-13);
  line-height: 1.4;
}

.row {
  display: grid;
  grid-template-columns: 84px minmax(0, 1fr);
  align-items: center;
  gap: 8px;
  font-size: var(--fs-12);
}

.row-label {
  color: var(--text-2);
}

.select {
  height: 26px;
  font-size: var(--fs-12);
}

.tools,
.inline {
  display: flex;
  align-items: center;
  gap: 4px;
}

.sep {
  width: 1px;
  height: 18px;
  margin: 0 2px;
  background: var(--line);
}

.icon-btn[aria-pressed="true"] {
  color: var(--accent);
  background: var(--accent-soft);
}

.swatch {
  width: 26px;
  height: 22px;
  margin-left: auto;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: none;
  cursor: pointer;
}

.inline .swatch {
  margin-left: 8px;
}

.swatch:disabled {
  opacity: 0.35;
}
</style>
