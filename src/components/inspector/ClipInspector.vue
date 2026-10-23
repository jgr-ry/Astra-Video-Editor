<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { AudioLines, Film, Image as ImageIcon, Scissors, SquareSplitVertical, Trash2, Volume2, VolumeX } from "@lucide/vue";
import type { Clip, MediaItem, Track } from "@/lib/types";
import { clipEnd, framesToUs } from "@/lib/timeline";
import { formatTimecode } from "@/lib/timecode";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import PropList from "./PropList.vue";

const props = defineProps<{ items: Array<{ track: Track; clip: Clip }> }>();
const tl = useTimeline();
const project = useProject();

const single = computed(() => (props.items.length === 1 ? props.items[0]! : null));
const mediaOf = (c: Clip): MediaItem | undefined => project.mediaById.get(c.source.mediaId);
const tc = (frames: number) => formatTimecode(frames / tl.fps, tl.rate);

/** Clips que suenan: los de audio y los de vídeo con audio sin separar. */
const audioItems = computed(() =>
  props.items.filter(({ track, clip }) => {
    const m = mediaOf(clip);
    if (!m?.info.audio) return false;
    return track.kind === "audio" || !clip.audioDetached;
  }),
);

const tab = ref<"video" | "audio">("video");
const hasVideo = computed(() => props.items.some(({ track }) => track.kind === "video"));
watch(
  () => props.items.map((x) => x.clip.id).join(),
  () => {
    if (!hasVideo.value) tab.value = "audio";
    else if (tab.value === "audio" && !audioItems.value.length) tab.value = "video";
  },
  { immediate: true },
);

const kindIcon = computed(() => {
  const s = single.value;
  if (!s) return Film;
  if (s.track.kind === "audio") return AudioLines;
  return mediaOf(s.clip)?.kind === "image" ? ImageIcon : Film;
});

const title = computed(() => {
  const s = single.value;
  if (s) return mediaOf(s.clip)?.name ?? "Clip";
  return `${props.items.length} clips`;
});

const timing = computed(() => {
  const s = single.value;
  if (!s) {
    const start = Math.min(...props.items.map((x) => x.clip.start));
    const end = Math.max(...props.items.map((x) => clipEnd(x.clip)));
    return [
      { label: "Desde", value: tc(start) },
      { label: "Hasta", value: tc(end) },
      { label: "Abarca", value: tc(end - start) },
    ];
  }
  const { clip, track } = s;
  const m = mediaOf(clip);
  const rows = [
    { label: "Pista", value: track.name },
    { label: "Inicio", value: tc(clip.start) },
    { label: "Fin", value: tc(clipEnd(clip)) },
    { label: "Duración", value: tc(clip.duration) },
  ];
  if (m?.kind !== "image") {
    const inS = clip.sourceInUs / 1e6;
    const outS = (clip.sourceInUs + framesToUs(clip.duration, tl.rate) * clip.speed) / 1e6;
    rows.push({ label: "Del medio", value: `${formatTimecode(inS, tl.rate)} – ${formatTimecode(outS, tl.rate)}` });
  }
  return rows;
});

const allEnabled = computed(() => props.items.every((x) => x.clip.enabled));
const ids = computed(() => props.items.map((x) => x.clip.id));
const audioIds = computed(() => audioItems.value.map((x) => x.clip.id));
const allMuted = computed(() => audioItems.value.length > 0 && audioItems.value.every((x) => x.clip.muted));

// --- Volumen en decibelios (como en el mezclador) ---
const MIN_DB = -60;
const MAX_DB = 12;
const toDb = (v: number) => (v <= 0 ? -Infinity : 20 * Math.log10(v));
const fromDb = (db: number) => (db <= MIN_DB ? 0 : Math.pow(10, db / 20));

const volume = computed(() => {
  const vals = audioItems.value.map((x) => x.clip.volume);
  if (!vals.length) return null;
  const first = vals[0]!;
  return vals.every((v) => Math.abs(v - first) < 1e-6) ? first : null;
});
const draftDb = ref<number | null>(null);
const shownDb = computed(() => draftDb.value ?? (volume.value == null ? 0 : Math.max(MIN_DB, toDb(volume.value))));
const dbLabel = computed(() => {
  if (volume.value == null && draftDb.value == null) return "Varios";
  const db = shownDb.value;
  if (db <= MIN_DB) return "−∞ dB";
  const r = Math.round(db * 10) / 10;
  return `${r > 0 ? "+" : r < 0 ? "−" : ""}${Math.abs(r).toLocaleString("es-ES", { maximumFractionDigits: 1 })} dB`;
});

function onVolumeInput(e: Event) {
  draftDb.value = Number((e.target as HTMLInputElement).value);
}

async function commitVolume(db: number) {
  // Un pequeño imán en 0 dB para volver fácilmente al volumen original.
  const snapped = Math.abs(db) < 0.6 ? 0 : db;
  await tl.edit({ op: "setClipProps", clipIds: audioIds.value, volume: fromDb(snapped) }, { select: false });
  draftDb.value = null;
}

function onVolumeChange(e: Event) {
  void commitVolume(Number((e.target as HTMLInputElement).value));
}

function onDbKey(e: KeyboardEvent) {
  if (e.key !== "Enter") return;
  const raw = (e.target as HTMLInputElement).value.replace(",", ".").replace("−", "-").replace(/[^\d.+-]/g, "");
  const n = Number(raw);
  if (raw && Number.isFinite(n)) void commitVolume(Math.min(MAX_DB, Math.max(MIN_DB, n)));
  (e.target as HTMLInputElement).blur();
}

const canSplit = computed(() => props.items.some((x) => tl.playhead > x.clip.start && tl.playhead < clipEnd(x.clip)));
const canSeparate = computed(() =>
  props.items.some(({ track, clip }) => track.kind === "video" && !clip.audioDetached && !!mediaOf(clip)?.info.audio),
);

function showInLibrary() {
  const s = single.value;
  if (!s) return;
  project.setScope({ kind: "all" });
  project.select(s.clip.source.mediaId);
  project.preview(s.clip.source.mediaId);
  tl.monitor = "source";
}
</script>

<template>
  <div class="clip-inspector">
    <header class="intro">
      <component :is="kindIcon" :size="16" class="kind" />
      <div class="names">
        <h2 class="truncate" :title="title">{{ title }}</h2>
        <button v-if="single" type="button" class="link faint" @click="showInLibrary">Ver el medio original</button>
      </div>
    </header>

    <div v-if="hasVideo && audioItems.length" class="tabs segmented" role="tablist">
      <button type="button" role="tab" :aria-selected="tab === 'video'" :aria-pressed="tab === 'video'" @click="tab = 'video'">Vídeo</button>
      <button type="button" role="tab" :aria-selected="tab === 'audio'" :aria-pressed="tab === 'audio'" @click="tab = 'audio'">Audio</button>
    </div>

    <template v-if="tab === 'video' || !audioItems.length">
      <PropList title="Tiempo" :rows="timing" />
      <section class="group">
        <label class="row-switch">
          <span>
            <strong>Clip activado</strong>
            <small class="faint">Si lo desactivas, no se ve ni se oye, pero sigue en su sitio.</small>
          </span>
          <input
            type="checkbox"
            class="switch"
            :checked="allEnabled"
            @change="tl.edit({ op: 'setClipProps', clipIds: ids, enabled: ($event.target as HTMLInputElement).checked }, { select: false })"
          />
        </label>
      </section>
    </template>

    <template v-if="tab === 'audio' && audioItems.length">
      <section class="group">
        <h3>Volumen</h3>
        <div class="volume">
          <button
            type="button"
            class="icon-btn"
            :aria-pressed="allMuted"
            :title="allMuted ? 'Activar el sonido del clip' : 'Silenciar el clip'"
            :aria-label="allMuted ? 'Activar el sonido del clip' : 'Silenciar el clip'"
            @click="tl.edit({ op: 'setClipProps', clipIds: audioIds, muted: !allMuted }, { select: false })"
          >
            <VolumeX v-if="allMuted" />
            <Volume2 v-else />
          </button>
          <input
            type="range"
            :min="MIN_DB"
            :max="MAX_DB"
            step="0.5"
            :value="shownDb"
            :disabled="allMuted"
            aria-label="Volumen del clip en decibelios"
            @input="onVolumeInput"
            @change="onVolumeChange"
          />
          <input
            :key="dbLabel"
            class="input db num"
            :value="dbLabel"
            :disabled="allMuted"
            aria-label="Volumen en dB (escribe un valor y pulsa Intro)"
            title="Escribe un valor en dB y pulsa Intro"
            @keydown="onDbKey"
            @focus="($event.target as HTMLInputElement).select()"
          />
        </div>
        <div class="presets">
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(-6)">−6 dB</button>
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(0)">Original</button>
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(6)">+6 dB</button>
        </div>
        <p class="hint faint">Puedes subirlo hasta +12 dB por encima del original.</p>
      </section>
    </template>

    <section class="group actions">
      <button type="button" class="btn small" :disabled="!canSplit" @click="tl.split()"><Scissors :size="14" />Dividir</button>
      <button v-if="canSeparate" type="button" class="btn small" @click="tl.edit({ op: 'separateAudio', clipIds: ids })"><SquareSplitVertical :size="14" />Separar audio</button>
      <button type="button" class="btn small del" @click="tl.remove(false)"><Trash2 :size="14" />Eliminar</button>
    </section>
  </div>
</template>

<style scoped>
.intro {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 14px;
}

.kind {
  flex: none;
  margin-top: 2px;
  color: var(--accent);
}

.names {
  display: grid;
  gap: 2px;
  min-width: 0;
}

h2 {
  font-size: var(--fs-15, 15px);
  font-weight: var(--fw-semibold);
}

.link {
  justify-self: start;
  padding: 0;
  border: 0;
  background: none;
  font-size: var(--fs-12);
  cursor: pointer;
}

.link:hover {
  color: var(--accent);
  text-decoration: underline;
}

.tabs {
  display: flex;
  margin: 0 14px 12px;
}

.tabs button {
  flex: 1;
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
  line-height: 1.35;
}

.volume {
  display: flex;
  align-items: center;
  gap: 8px;
}

.volume input[type="range"] {
  flex: 1;
  min-width: 0;
  accent-color: var(--accent);
}

.db {
  width: 72px;
  height: 26px;
  text-align: right;
  font-size: var(--fs-12);
}

.presets {
  display: flex;
  gap: 6px;
  margin-top: 10px;
}

.hint {
  margin-top: 10px;
  font-size: var(--fs-11);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.actions .btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.btn.del:hover {
  color: var(--danger);
}
</style>
