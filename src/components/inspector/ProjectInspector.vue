<script setup lang="ts">
import { computed, reactive, watch } from "vue";
import { FolderSearch, Unlink } from "@lucide/vue";
import { useProject } from "@/stores/project";
import { FRAME_RATES, SAMPLE_RATES, rateKey, validateSettings } from "@/lib/projectSettings";
import { aspectLabel, formatBytes, formatDate } from "@/lib/format";
import { formatDuration } from "@/lib/timecode";
import type { ProjectSettings } from "@/lib/types";
import * as flows from "@/lib/workflows";
import { api } from "@/lib/api";
import PropList from "./PropList.vue";

const project = useProject();
const p = computed(() => project.project!);

const draft = reactive({ width: 1920, height: 1080, fps: "30/1", sampleRate: 48000, channels: 2 });

function load() {
  const s = p.value.settings;
  Object.assign(draft, { width: s.width, height: s.height, fps: rateKey(s.frameRate), sampleRate: s.sampleRate, channels: s.audioChannels });
}
watch(() => p.value.settings, load, { immediate: true });

const edited = computed<ProjectSettings>(() => {
  const [num, den] = draft.fps.split("/").map(Number) as [number, number];
  return { width: draft.width, height: draft.height, frameRate: { num, den }, sampleRate: draft.sampleRate, audioChannels: draft.channels };
});
const changed = computed(() => JSON.stringify(edited.value) !== JSON.stringify(p.value.settings));
const error = computed(() => validateSettings(edited.value));
const fpsOptions = computed(() =>
  FRAME_RATES.some((f) => f.key === draft.fps) ? FRAME_RATES : [...FRAME_RATES, { key: draft.fps, label: draft.fps, rate: p.value.settings.frameRate }],
);

const totals = computed(() => {
  const media = project.media;
  return [
    { label: "Medios", value: String(media.length) },
    { label: "Duración total", value: formatDuration(media.reduce((s, m) => s + (m.info.duration ?? 0), 0)) },
    { label: "Tamaño en disco", value: formatBytes(media.reduce((s, m) => s + m.fingerprint.size, 0)) },
    { label: "Carpetas", value: String(p.value.bins.length) },
    { label: "Creado", value: formatDate(p.value.createdAt) },
    { label: "Formato", value: `Astra v${p.value.formatVersion}` },
  ];
});

const apply = () => project.run(() => api.updateProjectSettings(edited.value), "No se pudieron aplicar los ajustes");
</script>

<template>
  <div class="project-inspector">
    <header class="intro">
      <h2 class="truncate">{{ p.name }}</h2>
      <button v-if="project.snapshot?.path" type="button" class="path" :title="`${project.snapshot.path}\nMostrar en el Explorador`" @click="flows.revealInFolder(project.snapshot!.path!)">
        <FolderSearch :size="13" /><span class="truncate">{{ project.snapshot.path }}</span>
      </button>
      <p v-else class="faint unsaved">Este proyecto aún no se ha guardado.</p>
    </header>

    <div v-if="project.missingCount" class="alert">
      <Unlink :size="15" />
      <div>
        <p>{{ project.missingCount }} medio(s) no se encuentran en su ruta.</p>
        <button type="button" class="btn small" @click="flows.searchMissingDialog()">Buscar en una carpeta…</button>
      </div>
    </div>

    <section class="group">
      <h3>Secuencia</h3>
      <form class="form" @submit.prevent="apply">
        <label class="field">
          <span>Ancho</span>
          <input v-model.number="draft.width" type="number" min="16" max="16384" step="2" class="input num" />
        </label>
        <label class="field">
          <span>Alto</span>
          <input v-model.number="draft.height" type="number" min="16" max="16384" step="2" class="input num" />
        </label>
        <label class="field">
          <span>Fotogramas por segundo</span>
          <select v-model="draft.fps" class="select">
            <option v-for="f in fpsOptions" :key="f.key" :value="f.key">{{ f.label }}</option>
          </select>
        </label>
        <label class="field">
          <span>Muestreo</span>
          <select v-model.number="draft.sampleRate" class="select">
            <option v-for="s in SAMPLE_RATES" :key="s" :value="s">{{ s / 1000 }} kHz</option>
          </select>
        </label>
        <label class="field">
          <span>Canales</span>
          <select v-model.number="draft.channels" class="select">
            <option :value="1">Mono</option>
            <option :value="2">Estéreo</option>
            <option :value="6">5.1</option>
          </select>
        </label>
        <div class="field">
          <span>Relación de aspecto</span>
          <p class="aspect num">{{ aspectLabel(draft.width, draft.height) }}</p>
        </div>
        <p v-if="error" class="error">{{ error }}</p>
        <div v-if="changed" class="actions">
          <button type="button" class="btn small" @click="load">Descartar</button>
          <button type="submit" class="btn small primary" :disabled="!!error">Aplicar</button>
        </div>
      </form>
    </section>

    <PropList title="Resumen" :rows="totals" />

    <section class="group">
      <h3>Archivos</h3>
      <div class="file-actions">
        <button type="button" class="btn small" :disabled="!project.media.length" @click="flows.collectMedia()">Recopilar medios…</button>
        <button type="button" class="btn small" @click="flows.duplicateProject()">Duplicar proyecto…</button>
      </div>
      <p class="hint faint">Recopilar copia los medios a una carpeta junto al proyecto para llevarlo a otro equipo.</p>
    </section>
  </div>
</template>

<style scoped>
.intro {
  padding: 14px 14px 12px;
}

h2 {
  font-size: var(--fs-15);
  font-weight: var(--fw-semibold);
}

.path {
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  margin: 4px 0 0 -4px;
  padding: 3px 4px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--text-3);
  font-size: var(--fs-11);
}

.path:hover {
  background: var(--hover);
  color: var(--text-2);
}

.unsaved {
  margin-top: 4px;
  font-size: var(--fs-12);
}

.group {
  padding: 12px 14px;
  border-top: 1px solid var(--line);
}

h3 {
  margin-bottom: 10px;
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.form {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}

.aspect {
  height: 30px;
  display: flex;
  align-items: center;
  color: var(--text-2);
}

.error {
  grid-column: 1 / -1;
  color: var(--danger);
  font-size: var(--fs-12);
}

.actions {
  grid-column: 1 / -1;
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}

.alert {
  display: flex;
  gap: 10px;
  margin: 0 14px 12px;
  padding: 10px 12px;
  border-radius: var(--r-control);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-12);
}

.alert .btn {
  margin-top: 8px;
}

.alert svg {
  flex: none;
  margin-top: 1px;
}

.file-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.hint {
  margin-top: 8px;
  font-size: var(--fs-11);
  line-height: var(--lh-tight);
}
</style>
