<script setup lang="ts">
import { computed } from "vue";
import { FolderSearch, RefreshCw, Star, Unlink } from "@lucide/vue";
import type { MediaItem } from "@/lib/types";
import { fileUrl } from "@/lib/api";
import { formatDuration, formatFps } from "@/lib/timecode";
import {
  codecName,
  containerName,
  displaySize,
  formatBitrate,
  formatBytes,
  formatChannels,
  formatDate,
  formatSampleRate,
  kindLabel,
  previewSupportLabel,
  resolutionLabel,
} from "@/lib/format";
import { useProject } from "@/stores/project";
import { useJobs } from "@/stores/jobs";
import * as flows from "@/lib/workflows";
import PropList from "./PropList.vue";
import WaveformCanvas from "@/components/common/WaveformCanvas.vue";
import InlineRename from "@/components/library/InlineRename.vue";

const props = defineProps<{ item: MediaItem }>();
const project = useProject();
const jobs = useJobs();

const rt = computed(() => project.runtime[props.item.id]);
const proxyJob = computed(() => jobs.forMedia(props.item.id, "proxy"));
const thumb = computed(() => (rt.value?.thumbnail ? fileUrl(rt.value.thumbnail) : null));
const bin = computed(() => project.project?.bins.find((b) => b.id === props.item.binId)?.name ?? "Raíz");
const collections = computed(() => project.project?.collections.filter((c) => c.mediaIds.includes(props.item.id)).map((c) => c.name) ?? []);

const general = computed(() => {
  const m = props.item;
  const rows = [
    { label: "Tipo", value: kindLabel(m) },
    { label: "Formato", value: containerName(m.info.container, m.path), hint: m.info.containerLong },
    { label: "Tamaño", value: formatBytes(m.fingerprint.size) },
  ];
  if (m.info.duration) rows.splice(1, 0, { label: "Duración", value: formatDuration(m.info.duration) });
  if (m.info.bitRate && m.kind !== "image") rows.push({ label: "Tasa de bits", value: formatBitrate(m.info.bitRate) });
  if (m.info.creationTime) rows.push({ label: "Grabado", value: formatDate(m.info.creationTime) });
  rows.push({ label: "Importado", value: formatDate(m.importedAt) });
  rows.push({ label: "Carpeta", value: bin.value });
  if (collections.value.length) rows.push({ label: "Colecciones", value: collections.value.join(", ") });
  return rows;
});

const video = computed(() => {
  const v = props.item.info.video;
  if (!v || props.item.kind === "audio") return null;
  const [w, h] = displaySize(v);
  const rows: Array<{ label: string; value: string; hint?: string; tone?: "warn" | "ok" | "accent" }> = [
    { label: "Resolución", value: resolutionLabel(w, h) },
    { label: "Códec", value: codecName(v.codec) + (v.profile ? ` (${v.profile})` : ""), hint: v.codecLong },
  ];
  if (props.item.kind === "video") {
    rows.push({
      label: "Fotogramas/s",
      value: v.variableFrameRate ? `${formatFps(v.frameRate)} (variable)` : formatFps(v.frameRate),
      tone: v.variableFrameRate ? "warn" : undefined,
      hint: v.variableFrameRate ? "Los fotogramas no llegan a intervalos regulares (típico de móviles). Astra lo tiene en cuenta al editar." : undefined,
    });
  }
  if (v.rotation) rows.push({ label: "Rotación", value: `${v.rotation}°` });
  if (v.pixelFormat) rows.push({ label: "Píxeles", value: v.pixelFormat + (v.bitDepth ? `, ${v.bitDepth} bits` : "") });
  if (v.colorPrimaries || v.colorSpace) rows.push({ label: "Color", value: [v.colorPrimaries, v.colorTransfer].filter(Boolean).join(" / ") || v.colorSpace || "—" });
  if (v.hdr) rows.push({ label: "Rango dinámico", value: "HDR", tone: "accent", hint: "La vista previa lo muestra en SDR." });
  if (v.bitRate) rows.push({ label: "Tasa de vídeo", value: formatBitrate(v.bitRate) });
  return rows;
});

const audio = computed(() => {
  const a = props.item.info.audio;
  if (!a) return null;
  const rows = [
    { label: "Códec", value: codecName(a.codec), hint: a.codecLong },
    { label: "Muestreo", value: formatSampleRate(a.sampleRate) },
    { label: "Canales", value: formatChannels(a.channels, a.channelLayout) },
  ];
  if (a.bitRate) rows.push({ label: "Tasa de audio", value: formatBitrate(a.bitRate) });
  if (props.item.info.audioStreamCount > 1) rows.push({ label: "Pistas de audio", value: String(props.item.info.audioStreamCount) });
  return rows;
});

const preview = computed(() => {
  const r = rt.value;
  if (!r) return [];
  return [
    { label: "Reproducción", value: previewSupportLabel(r.preview), tone: r.preview === "needsProxy" ? ("warn" as const) : undefined },
    {
      label: "Proxy",
      value: proxyJob.value ? `Creando… ${Math.round((proxyJob.value.progress ?? 0) * 100)} %` : r.proxy ? "Disponible" : "No",
      tone: r.proxy ? ("ok" as const) : undefined,
    },
  ];
});

async function rename(name: string) {
  project.renamingId = null;
  await project.renameMedia(props.item.id, name);
}
</script>

<template>
  <div class="media-inspector">
    <div class="hero">
      <img v-if="thumb && item.kind !== 'audio'" :src="thumb" alt="" draggable="false" />
      <div v-else-if="item.kind === 'audio'" class="hero-wave">
        <WaveformCanvas :item="item" :ready="!!rt?.waveform" />
      </div>
    </div>

    <div class="ident">
      <InlineRename v-if="project.renamingId === item.id" :value="item.name" label="Nombre del medio" @commit="rename" @cancel="project.renamingId = null" />
      <button v-else type="button" class="name" title="Cambiar nombre (F2)" @click="project.renamingId = item.id">{{ item.name }}</button>
      <button
        type="button"
        class="icon-btn fav"
        :class="{ on: item.favorite }"
        :aria-pressed="item.favorite"
        :title="item.favorite ? 'Quitar de favoritos' : 'Añadir a favoritos'"
        aria-label="Favorito"
        @click="project.setFavorite([item.id], !item.favorite)"
      >
        <Star />
      </button>
    </div>
    <button type="button" class="path" :title="`${item.path}\nMostrar en el Explorador`" :disabled="!rt?.online" @click="flows.revealInFolder(item.path)">
      <FolderSearch :size="13" />
      <span class="truncate">{{ item.path }}</span>
    </button>

    <div v-if="rt && !rt.online" class="alert">
      <Unlink :size="15" />
      <div>
        <p>No se encuentra el archivo original.</p>
        <div class="alert-actions">
          <button type="button" class="btn small primary" @click="flows.relinkMedia(item.id)">Localizar…</button>
          <button type="button" class="btn small" @click="flows.searchMissingDialog()">Buscar en una carpeta…</button>
        </div>
      </div>
    </div>
    <div v-else-if="rt?.changed" class="alert warn">
      <p>El archivo ha cambiado en el disco desde que se importó.</p>
    </div>

    <PropList title="General" :rows="general" />
    <PropList v-if="video" :title="item.kind === 'image' ? 'Imagen' : 'Vídeo'" :rows="video" />
    <PropList v-if="audio" title="Audio" :rows="audio" />
    <PropList v-if="rt?.online && item.kind !== 'image'" title="Previsualización" :rows="preview">
      <button type="button" class="btn small proxy-btn" :disabled="!!proxyJob" @click="flows.generateProxy(item.id)">
        <RefreshCw />{{ rt?.proxy ? "Regenerar proxy" : "Crear proxy" }}
      </button>
    </PropList>
  </div>
</template>

<style scoped>
.hero {
  margin: 12px 14px 10px;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 8px;
  background: var(--stage);
  box-shadow: inset 0 0 0 1px var(--line);
}

.hero img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}

.hero-wave {
  height: 100%;
  padding: 14% 8%;
}

.ident {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 0 10px 0 14px;
}

.name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 2px 4px;
  margin-left: -4px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  font-size: var(--fs-15);
  font-weight: var(--fw-semibold);
  text-align: left;
}

.name:hover {
  background: var(--hover);
}

.fav.on {
  color: #ffd166;
}

.fav.on svg {
  fill: currentColor;
}

.path {
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: calc(100% - 20px);
  margin: 2px 10px 12px;
  padding: 3px 4px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--text-3);
  font-size: var(--fs-11);
  text-align: left;
}

.path:hover:not(:disabled) {
  background: var(--hover);
  color: var(--text-2);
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

.alert.warn {
  background: var(--warn-soft);
  color: var(--warn);
}

.alert svg {
  flex: none;
  margin-top: 1px;
}

.alert-actions {
  display: flex;
  gap: 6px;
  margin-top: 8px;
}

.proxy-btn {
  margin-top: 10px;
}
</style>
