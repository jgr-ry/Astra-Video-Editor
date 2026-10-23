<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import Modal from "@/components/common/Modal.vue";
import AspectGlyph from "./AspectGlyph.vue";
import { useApp } from "@/stores/app";
import { aspectLabel } from "@/lib/format";
import { formatFps } from "@/lib/timecode";
import * as flows from "@/lib/workflows";
import type { ProjectSettings } from "@/lib/types";
import { FRAME_RATES, SAMPLE_RATES, validateSettings } from "@/lib/projectSettings";

const emit = defineEmits<{ close: [] }>();
const app = useApp();

const name = ref("");
const selected = ref<string>(app.templates[0]?.id ?? "custom");
const custom = reactive<ProjectSettings>({
  width: 1920,
  height: 1080,
  frameRate: { num: 30, den: 1 },
  sampleRate: 48000,
  audioChannels: 2,
});
const fpsKey = ref("30/1");
const creating = ref(false);

const settings = computed<ProjectSettings>(() => {
  if (selected.value === "custom") {
    const [num, den] = fpsKey.value.split("/").map(Number) as [number, number];
    return { ...custom, frameRate: { num, den } };
  }
  return app.templates.find((t) => t.id === selected.value)?.settings ?? custom;
});

const error = computed(() => validateSettings(settings.value));

async function create() {
  if (error.value || creating.value) return;
  creating.value = true;
  try {
    if (await flows.createProject(name.value, settings.value)) emit("close");
  } finally {
    creating.value = false;
  }
}
</script>

<template>
  <Modal title="Nuevo proyecto" :width="720" @close="emit('close')">
    <form id="new-project" class="form" @submit.prevent="create">
      <label class="field name">
        <span>Nombre</span>
        <input v-model="name" class="input" placeholder="Proyecto sin título" maxlength="200" data-autofocus />
      </label>

      <fieldset class="formats">
        <legend>Formato de la secuencia</legend>
        <div class="grid" role="radiogroup">
          <label v-for="t in app.templates" :key="t.id" class="card" :class="{ on: selected === t.id }">
            <input v-model="selected" type="radio" name="tpl" :value="t.id" class="sr-only" />
            <AspectGlyph :width="t.settings.width" :height="t.settings.height" :box="24" class="g" />
            <span class="c-name">{{ t.name }}</span>
            <span class="c-spec num">{{ t.settings.width }} × {{ t.settings.height }}, {{ formatFps(t.settings.frameRate) }} fps</span>
            <span class="c-desc faint">{{ t.description }}</span>
          </label>
          <label class="card" :class="{ on: selected === 'custom' }">
            <input v-model="selected" type="radio" name="tpl" value="custom" class="sr-only" />
            <AspectGlyph :width="custom.width || 16" :height="custom.height || 9" :box="24" class="g" />
            <span class="c-name">Personalizado</span>
            <span class="c-spec">Elige resolución y frecuencia</span>
          </label>
        </div>
      </fieldset>

      <div v-if="selected === 'custom'" class="custom">
        <label class="field">
          <span>Ancho (px)</span>
          <input v-model.number="custom.width" type="number" min="16" max="16384" step="2" class="input num" />
        </label>
        <label class="field">
          <span>Alto (px)</span>
          <input v-model.number="custom.height" type="number" min="16" max="16384" step="2" class="input num" />
        </label>
        <label class="field">
          <span>Fotogramas por segundo</span>
          <select v-model="fpsKey" class="select">
            <option v-for="f in FRAME_RATES" :key="f.key" :value="f.key">{{ f.label }}</option>
          </select>
        </label>
        <label class="field">
          <span>Muestreo de audio</span>
          <select v-model.number="custom.sampleRate" class="select">
            <option v-for="s in SAMPLE_RATES" :key="s" :value="s">{{ s / 1000 }} kHz</option>
          </select>
        </label>
        <p class="aspect faint num">Relación de aspecto {{ aspectLabel(custom.width, custom.height) }}</p>
      </div>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
    </form>
    <template #footer>
      <button type="button" class="btn" @click="emit('close')">Cancelar</button>
      <button type="submit" form="new-project" class="btn primary" :disabled="!!error || creating">Crear proyecto</button>
    </template>
  </Modal>
</template>

<style scoped>
.form {
  display: grid;
  gap: var(--sp-5);
}

.name {
  max-width: 360px;
}

fieldset {
  margin: 0;
  padding: 0;
  border: 0;
}

legend {
  margin-bottom: 6px;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: var(--sp-2);
}

.card {
  display: grid;
  grid-template-columns: auto 1fr;
  grid-template-rows: auto auto auto;
  column-gap: var(--sp-3);
  align-items: center;
  padding: 10px 12px;
  border: 1px solid var(--line);
  border-radius: var(--r-panel);
  background: var(--panel-2);
  transition: border-color var(--dur-fast);
}

.card:hover {
  border-color: var(--line-strong);
}

.card.on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent);
  background: var(--accent-softer);
}

.card:has(input:focus-visible) {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.g {
  grid-row: 1 / span 3;
  color: var(--text-2);
}

.card.on .g {
  color: var(--accent-text);
}

.c-name {
  font-weight: var(--fw-medium);
}

.c-spec {
  color: var(--text-2);
  font-size: var(--fs-12);
}

.c-desc {
  font-size: var(--fs-12);
}

.custom {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: var(--sp-3);
}

.aspect {
  grid-column: 1 / -1;
  font-size: var(--fs-12);
}

.error {
  color: var(--danger);
  font-size: var(--fs-12);
}
</style>
