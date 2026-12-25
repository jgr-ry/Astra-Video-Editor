<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { AudioLines, CircleAlert, CircleCheck, Clapperboard, Film, FolderOpen, Globe, LoaderCircle, Music } from "@lucide/vue";
import { save } from "@tauri-apps/plugin-dialog";
import { videoDir } from "@tauri-apps/api/path";
import Modal from "@/components/common/Modal.vue";
import { api, AstraError } from "@/lib/api";
import { formatBytes, baseName, dirName } from "@/lib/format";
import { formatDuration } from "@/lib/timecode";
import { EXPORT_PRESETS, presetResolution, resolutionChoices, sanitizeFileName, joinPath, type ExportPreset } from "@/lib/exportOptions";
import * as flows from "@/lib/workflows";
import type { ExportCheck, ExportFormat, ExportOption, ExportQuality, ExportSettings, JobInfo, Uuid } from "@/lib/types";
import { useProject } from "@/stores/project";
import { useTimeline } from "@/stores/timeline";
import { useJobs } from "@/stores/jobs";
import { useNotices } from "@/stores/notices";
import { useDialogs } from "@/stores/dialogs";

const emit = defineEmits<{ close: [] }>();
const project = useProject();
const tl = useTimeline();
const jobs = useJobs();

const STORE_KEY = "astra.export.v1";
interface Remembered {
  format: ExportFormat;
  quality: ExportQuality;
  hardware: boolean;
  folder: string;
}
function remembered(): Partial<Remembered> {
  try {
    return JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}") as Partial<Remembered>;
  } catch {
    return {};
  }
}
function remember(r: Remembered) {
  try {
    localStorage.setItem(STORE_KEY, JSON.stringify(r));
  } catch {
    // Solo es una comodidad: sin almacenamiento se usan los valores por defecto.
  }
}

const options = ref<ExportOption[] | null>(null);
const loadError = ref<string | null>(null);
const settings = project.project!.settings;
const resolutions = computed(() => resolutionChoices(settings.width, settings.height));

const prev = remembered();
const form = reactive({
  name: sanitizeFileName(project.project!.name) || "Exportación",
  folder: prev.folder ?? "",
  format: (prev.format ?? "mp4H264") as ExportFormat,
  resolution: `${settings.width}x${settings.height}`,
  quality: (prev.quality ?? "balanced") as ExportQuality,
  hardware: prev.hardware ?? true,
  range: (tl.inPoint != null || tl.outPoint != null ? "inout" : "all") as "all" | "inout",
});

const hasRange = computed(() => tl.inPoint != null || tl.outPoint != null);

// --- Destinos (preajustes) ---
const presetAvailable = (p: ExportPreset) => !!options.value?.find((o) => o.format === p.format)?.available;
function applyPreset(p: ExportPreset) {
  form.format = p.format;
  form.quality = p.quality;
  form.resolution = presetResolution(p, resolutions.value);
}
/** El preajuste que coincide con los ajustes actuales (si alguno). */
const activePreset = computed(() =>
  EXPORT_PRESETS.find(
    (p) => p.format === form.format && p.quality === form.quality && (!option.value?.video || presetResolution(p, resolutions.value) === form.resolution),
  )?.id ?? null,
);
const option = computed(() => options.value?.find((o) => o.format === form.format));
const hasHardware = computed(() => !!option.value?.encoders.some((e) => e.hardware));
const hasSoftware = computed(() => !!option.value?.encoders.some((e) => !e.hardware));

const ICONS: Record<ExportFormat, unknown> = {
  mp4H264: Film,
  mp4Hevc: Film,
  webmVp9: Globe,
  movProres: Clapperboard,
  m4a: Music,
  mp3: Music,
  wav: AudioLines,
};

const exportSettings = computed<ExportSettings>(() => {
  const [w, h] = form.resolution.split("x").map(Number) as [number, number];
  const ext = option.value?.extension ?? "mp4";
  const range = form.range === "inout" && hasRange.value ? { start: tl.inPoint ?? 0, end: tl.outPoint ?? tl.duration } : null;
  return {
    path: form.folder ? joinPath(form.folder, `${sanitizeFileName(form.name) || "Exportación"}.${ext}`) : "",
    format: form.format,
    width: w,
    height: h,
    quality: form.quality,
    hardware: form.hardware && hasHardware.value,
    encoder: null,
    range,
  };
});

// --- Comprobación previa (duración, tamaño, espacio y errores) ---
const check = ref<ExportCheck | null>(null);
const checkError = ref<string | null>(null);
const checking = ref(false);
let checkTimer = 0;
let checkSeq = 0;

function scheduleCheck() {
  window.clearTimeout(checkTimer);
  checkTimer = window.setTimeout(runCheck, 250);
}

async function runCheck() {
  if (!option.value?.available || !exportSettings.value.path) {
    check.value = null;
    checkError.value = null;
    return;
  }
  const seq = ++checkSeq;
  checking.value = true;
  try {
    const r = await api.exportCheck(exportSettings.value);
    if (seq !== checkSeq) return;
    check.value = r;
    checkError.value = r.error;
  } catch (e) {
    if (seq !== checkSeq) return;
    check.value = null;
    checkError.value = e instanceof AstraError ? e.message : String(e);
  } finally {
    if (seq === checkSeq) checking.value = false;
  }
}

watch(exportSettings, scheduleCheck, { deep: true });

onMounted(async () => {
  try {
    options.value = await api.exportOptions();
    if (!option.value?.available) form.format = options.value.find((o) => o.available)?.format ?? form.format;
  } catch (e) {
    loadError.value = e instanceof AstraError ? e.message : String(e);
  }
  if (!form.folder) {
    const p = project.snapshot?.path;
    if (p) form.folder = dirName(p);
    else {
      try {
        form.folder = await videoDir();
      } catch {
        form.folder = "";
      }
    }
  }
  scheduleCheck();
});

onBeforeUnmount(() => window.clearTimeout(checkTimer));

async function chooseLocation() {
  const ext = option.value?.extension ?? "mp4";
  const picked = await save({
    title: "Exportar como",
    defaultPath: exportSettings.value.path || `${form.name}.${ext}`,
    filters: [{ name: option.value?.label ?? ext.toUpperCase(), extensions: [ext] }],
  });
  if (!picked) return;
  replaceConfirmed.value = picked;
  form.folder = dirName(picked);
  form.name = baseName(picked).replace(/\.[^.]+$/, "") || form.name;
}

// --- Exportación en curso ---
const phase = ref<"setup" | "running" | "done" | "failed">("setup");
const jobId = ref<Uuid | null>(null);
const outPath = ref("");
const startedAt = ref(0);
const failure = ref<string | null>(null);
const starting = ref(false);
const now = ref(Date.now());
let clock = 0;

const job = computed<JobInfo | undefined>(() => (jobId.value ? jobs.jobs.get(jobId.value) : undefined));
const progress = computed(() => job.value?.progress ?? 0);
const queued = computed(() => job.value?.state === "queued");
const elapsed = computed(() => Math.max(0, (now.value - startedAt.value) / 1000));
const remaining = computed(() => {
  const p = progress.value;
  if (p < 0.03 || elapsed.value < 2) return null;
  return (elapsed.value * (1 - p)) / p;
});

const canExport = computed(() => !!option.value?.available && !!exportSettings.value.path && !checkError.value && !checking.value && !starting.value);

/** Archivo que ya se aceptó reemplazar en el diálogo del sistema. */
const replaceConfirmed = ref("");

/** Pregunta antes de reemplazar un archivo que ya existe. */
async function mayWrite(): Promise<boolean> {
  const { exists, path } = await api.exportCheck(exportSettings.value);
  const confirmed = path === replaceConfirmed.value;
  // Vale para una sola exportación: la siguiente al mismo sitio vuelve a preguntar.
  replaceConfirmed.value = "";
  if (!exists || confirmed) return true;
  const choice = await useDialogs().ask({
    title: `Ya existe «${baseName(path)}»`,
    message: "Si continúas, se reemplazará por la exportación nueva.",
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "replace", label: "Reemplazar", kind: "danger" },
    ],
    cancelId: "cancel",
  });
  return choice === "replace";
}

async function start() {
  if (!canExport.value) return;
  starting.value = true;
  try {
    if (!(await mayWrite())) return;
    const r = await api.startExport(exportSettings.value);
    remember({ format: form.format, quality: form.quality, hardware: form.hardware, folder: form.folder });
    jobId.value = r.jobId;
    outPath.value = r.path;
    startedAt.value = Date.now();
    phase.value = "running";
    clock = window.setInterval(() => (now.value = Date.now()), 500);
    const done = await jobs.whenFinished(r.jobId);
    window.clearInterval(clock);
    // Si el diálogo ya se cerró («Seguir editando»), el resultado llega como aviso.
    if (closed) {
      const path = r.path;
      if (done.state === "succeeded") {
        useNotices().push({ level: "success", title: "Exportación terminada", detail: baseName(path), action: { label: "Mostrar en la carpeta", run: () => void flows.revealInFolder(path) } }, 12_000);
      } else if (done.state === "failed") {
        useNotices().push({ level: "error", title: "La exportación falló", detail: done.error?.message ?? null });
      }
      return;
    }
    if (done.state === "succeeded") phase.value = "done";
    else if (done.state === "cancelled") phase.value = "setup";
    else {
      failure.value = done.error?.message ?? "La exportación falló.";
      phase.value = "failed";
    }
  } catch (e) {
    useNotices().error(e, "No se pudo exportar");
  } finally {
    starting.value = false;
  }
}

function cancelExport() {
  if (jobId.value) void jobs.cancel(jobId.value);
}

let closed = false;
onBeforeUnmount(() => {
  closed = true;
  window.clearInterval(clock);
});

const summary = computed(() => {
  const c = check.value;
  if (!c) return [];
  const rows = [
    { label: "Duración", value: formatDuration(c.durationSeconds) },
    { label: "Tamaño estimado", value: `≈ ${formatBytes(c.estimatedBytes)}` },
  ];
  if (c.freeBytes != null) rows.push({ label: "Espacio libre", value: formatBytes(c.freeBytes) });
  if (c.encoderLabel) rows.push({ label: "Codificador", value: c.encoderLabel });
  return rows;
});

const title = computed(() =>
  phase.value === "running" ? "Exportando" : phase.value === "done" ? "Exportación terminada" : phase.value === "failed" ? "La exportación falló" : "Exportar",
);
</script>

<template>
  <Modal :title="title" :width="phase === 'setup' ? 840 : 520" :closable="phase !== 'running'" @close="emit('close')">
    <!-- Ajustes -->
    <form v-if="phase === 'setup'" id="export-form" class="setup" @submit.prevent="start">
      <fieldset class="formats">
        <legend class="sr-only">Formato</legend>
        <p v-if="loadError" class="error"><CircleAlert :size="15" />{{ loadError }}</p>
        <div v-else-if="!options" class="loading"><LoaderCircle :size="16" class="spin" />Comprobando los formatos disponibles en este equipo…</div>
        <template v-else>
          <p class="group-label">Vídeo</p>
          <label
            v-for="o in options.filter((x) => x.video)"
            :key="o.format"
            class="format"
            :class="{ on: form.format === o.format, off: !o.available }"
            :title="o.available ? o.description : 'Este equipo no tiene el codificador necesario para este formato.'"
          >
            <input v-model="form.format" type="radio" name="format" :value="o.format" :disabled="!o.available" class="sr-only" />
            <component :is="ICONS[o.format]" :size="17" class="f-icon" />
            <span class="f-text">
              <span class="f-name">{{ o.label }}</span>
              <span class="f-desc">{{ o.available ? o.description : "No disponible en este equipo" }}</span>
            </span>
          </label>
          <p class="group-label">Solo audio</p>
          <label
            v-for="o in options.filter((x) => !x.video)"
            :key="o.format"
            class="format"
            :class="{ on: form.format === o.format, off: !o.available }"
          >
            <input v-model="form.format" type="radio" name="format" :value="o.format" :disabled="!o.available" class="sr-only" />
            <component :is="ICONS[o.format]" :size="17" class="f-icon" />
            <span class="f-text">
              <span class="f-name">{{ o.label }}</span>
              <span class="f-desc">{{ o.available ? o.description : "No disponible en este equipo" }}</span>
            </span>
          </label>
        </template>
      </fieldset>

      <div class="fields">
        <div v-if="options" class="field">
          <span>Para…</span>
          <div class="presets" role="group" aria-label="Destino">
            <button
              v-for="p in EXPORT_PRESETS"
              :key="p.id"
              type="button"
              class="preset"
              :aria-pressed="activePreset === p.id"
              :disabled="!presetAvailable(p)"
              :title="presetAvailable(p) ? p.hint : 'Este equipo no tiene el codificador necesario.'"
              @click="applyPreset(p)"
            >
              {{ p.label }}
            </button>
          </div>
        </div>

        <label class="field">
          <span>Nombre del archivo</span>
          <div class="name-row">
            <input v-model="form.name" class="input" maxlength="200" data-autofocus aria-label="Nombre del archivo" />
            <span class="ext faint">.{{ option?.extension ?? "mp4" }}</span>
          </div>
        </label>

        <div class="field">
          <span>Guardar en</span>
          <div class="folder-row">
            <span class="folder truncate" :title="form.folder">{{ form.folder || "Elige una carpeta" }}</span>
            <button type="button" class="btn small" @click="chooseLocation"><FolderOpen :size="14" />Cambiar…</button>
          </div>
        </div>

        <label v-if="option?.video" class="field">
          <span>Resolución</span>
          <select v-model="form.resolution" class="select">
            <option v-for="r in resolutions" :key="r.key" :value="r.key">{{ r.label }}</option>
          </select>
        </label>

        <div class="field">
          <span>Calidad</span>
          <div class="segmented quality" role="radiogroup" aria-label="Calidad">
            <button type="button" :aria-pressed="form.quality === 'high'" @click="form.quality = 'high'">Alta</button>
            <button type="button" :aria-pressed="form.quality === 'balanced'" @click="form.quality = 'balanced'">Equilibrada</button>
            <button type="button" :aria-pressed="form.quality === 'small'" @click="form.quality = 'small'">Archivo pequeño</button>
          </div>
        </div>

        <label v-if="option?.video && hasHardware" class="row-switch">
          <span>
            <strong>Codificación por hardware</strong>
            <small class="faint">Usa la tarjeta gráfica: mucho más rápido.{{ hasSoftware ? "" : " Es la única opción en este equipo." }}</small>
          </span>
          <input v-model="form.hardware" type="checkbox" class="switch" :disabled="!hasSoftware" />
        </label>

        <div v-if="hasRange" class="field">
          <span>Qué exportar</span>
          <div class="segmented" role="radiogroup" aria-label="Qué exportar">
            <button type="button" :aria-pressed="form.range === 'all'" @click="form.range = 'all'">Toda la secuencia</button>
            <button type="button" :aria-pressed="form.range === 'inout'" @click="form.range = 'inout'">De entrada a salida</button>
          </div>
        </div>

        <dl v-if="summary.length" class="summary">
          <template v-for="r in summary" :key="r.label">
            <dt>{{ r.label }}</dt>
            <dd class="num">{{ r.value }}</dd>
          </template>
        </dl>
        <p v-if="checkError" class="error" role="alert"><CircleAlert :size="15" />{{ checkError }}</p>
      </div>
    </form>

    <!-- En curso -->
    <div v-else-if="phase === 'running'" class="running">
      <p class="file truncate" :title="outPath">{{ baseName(outPath) }}</p>
      <div class="bar" role="progressbar" :aria-valuenow="Math.round(progress * 100)" aria-valuemin="0" aria-valuemax="100">
        <div :style="{ width: `${progress * 100}%` }" />
      </div>
      <div class="stats num">
        <span>{{ queued ? "En cola, esperando a otra exportación…" : `${Math.floor(progress * 100)} %` }}</span>
        <span class="faint">{{ job?.message ?? "" }}</span>
        <span>{{ remaining != null ? `Quedan ${formatDuration(remaining)}` : `${formatDuration(elapsed)} transcurridos` }}</span>
      </div>
      <p class="hint faint">Puedes seguir editando: la exportación usa el proyecto tal y como estaba al empezar.</p>
    </div>

    <!-- Terminada -->
    <div v-else-if="phase === 'done'" class="result">
      <CircleCheck :size="34" class="ok" />
      <p class="file truncate" :title="outPath">{{ baseName(outPath) }}</p>
      <p class="faint truncate" :title="outPath">{{ dirName(outPath) }}</p>
      <p class="faint num">Tardó {{ formatDuration(elapsed) }}</p>
    </div>

    <div v-else class="result">
      <CircleAlert :size="34" class="bad" />
      <p class="error-text">{{ failure }}</p>
    </div>

    <template #footer>
      <template v-if="phase === 'setup'">
        <button type="button" class="btn" @click="emit('close')">Cancelar</button>
        <button type="submit" form="export-form" class="btn primary" :disabled="!canExport">
          <LoaderCircle v-if="starting" :size="14" class="spin" />Exportar
        </button>
      </template>
      <template v-else-if="phase === 'running'">
        <button type="button" class="btn" @click="cancelExport">Cancelar exportación</button>
        <button type="button" class="btn primary" @click="emit('close')">Seguir editando</button>
      </template>
      <template v-else-if="phase === 'done'">
        <button type="button" class="btn" @click="emit('close')">Cerrar</button>
        <button type="button" class="btn primary" @click="flows.revealInFolder(outPath)"><FolderOpen :size="14" />Mostrar en la carpeta</button>
      </template>
      <template v-else>
        <button type="button" class="btn" @click="emit('close')">Cerrar</button>
        <button type="button" class="btn primary" @click="phase = 'setup'">Volver a los ajustes</button>
      </template>
    </template>
  </Modal>
</template>

<style scoped>
.setup {
  display: grid;
  grid-template-columns: 290px minmax(0, 1fr);
  gap: 22px;
  min-height: 420px;
}

.formats {
  display: grid;
  align-content: start;
  gap: 4px;
  margin: 0;
  padding: 0 18px 0 0;
  border: 0;
  border-right: 1px solid var(--line);
}

.group-label {
  margin: 8px 0 4px;
  font-size: var(--fs-11);
  color: var(--text-3);
}

.group-label:first-of-type {
  margin-top: 0;
}

.format {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 8px;
  cursor: pointer;
}

.format:hover {
  background: var(--hover);
}

.format.on {
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1px var(--accent);
}

.format.off {
  opacity: 0.45;
  cursor: not-allowed;
}

.format:has(input:focus-visible) {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.f-icon {
  flex: none;
  margin-top: 1px;
  color: var(--text-2);
}

.format.on .f-icon {
  color: var(--accent);
}

.f-text {
  display: grid;
  gap: 2px;
}

.f-name {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}

.f-desc {
  font-size: var(--fs-11);
  line-height: 1.35;
  color: var(--text-3);
}

.fields {
  display: grid;
  align-content: start;
  gap: 16px;
}

.field {
  display: grid;
  gap: 6px;
}

.field > span:first-child {
  font-size: var(--fs-12);
  color: var(--text-2);
}

.name-row,
.folder-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.name-row .input {
  flex: 1;
}

.ext {
  font-size: var(--fs-13);
}

.folder {
  flex: 1;
  min-width: 0;
  padding: 6px 10px;
  border-radius: var(--r-control);
  background: var(--field);
  box-shadow: inset 0 0 0 1px var(--line);
  font-size: var(--fs-12);
}

.folder-row .btn,
.result .btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.quality {
  display: flex;
}

.quality button {
  flex: 1;
}

.row-switch {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.row-switch span {
  display: grid;
  gap: 2px;
  font-size: var(--fs-12);
}

.row-switch strong {
  font-weight: var(--fw-medium, 500);
}

.row-switch small {
  font-size: var(--fs-11);
}

.summary {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 6px 16px;
  margin: 4px 0 0;
  padding: 12px 14px;
  border-radius: 8px;
  background: var(--panel-2, var(--hover));
  font-size: var(--fs-12);
}

.summary dt {
  color: var(--text-3);
}

.summary dd {
  margin: 0;
  text-align: right;
}

.error {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin: 0;
  padding: 8px 10px;
  border-radius: var(--r-control);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-12);
  line-height: 1.4;
}

.error svg {
  flex: none;
  margin-top: 1px;
}

.loading {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.running {
  display: grid;
  gap: 12px;
  padding: 6px 0;
}

.file {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}

.bar {
  height: 6px;
  border-radius: 3px;
  background: var(--line-strong);
  overflow: hidden;
}

.bar > div {
  height: 100%;
  border-radius: 3px;
  background: var(--accent);
  transition: width 300ms linear;
}

.stats {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: var(--fs-12);
}

.hint {
  font-size: var(--fs-11);
}

.result {
  display: grid;
  justify-items: center;
  gap: 6px;
  padding: 10px 0;
  text-align: center;
  max-width: 100%;
}

.result p {
  max-width: 100%;
  font-size: var(--fs-12);
}

.ok {
  color: var(--ok);
}

.bad {
  color: var(--danger);
}

.error-text {
  color: var(--text);
  line-height: 1.45;
}

.spin {
  animation: spin 0.9s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.presets {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.preset {
  height: 28px;
  padding: 0 10px;
  border: 0;
  border-radius: 999px;
  background: var(--field);
  box-shadow: inset 0 0 0 1px var(--line);
  color: var(--text-2);
  font-size: var(--fs-12);
  cursor: pointer;
}

.preset:hover:not(:disabled) {
  color: var(--text);
}

.preset[aria-pressed="true"] {
  background: color-mix(in oklab, var(--accent) 22%, var(--field));
  box-shadow: inset 0 0 0 1px var(--accent);
  color: var(--text);
}

.preset:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>
