<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { AudioLines, Drum, PaintBucket, Rewind, AudioWaveform, Film, Image as ImageIcon, Scissors, ScissorsLineDashed, Snowflake, SquareSplitVertical, Trash2, Type, Volume2, VolumeX, Wand2 } from "@lucide/vue";
import * as flows from "@/lib/workflows";
import type { Clip, MediaItem, Track, VoiceFx } from "@/lib/types";
import { clipEnd, fillOf, framesToUs, mediaIdOf, textOf } from "@/lib/timeline";
import InspectorVideo from "./InspectorVideo.vue";
import InspectorColor from "./InspectorColor.vue";
import InspectorText from "./InspectorText.vue";
import InspectorFill from "./InspectorFill.vue";
import SliderField from "./SliderField.vue";
import { formatTimecode } from "@/lib/timecode";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import PropList from "./PropList.vue";
import KeyButton from "./KeyButton.vue";
import { EQ_PRESETS, VOICE_FX } from "@/lib/audioFx";
import type { DenoiseStrength, EqPreset } from "@/lib/types";
import { lookOf } from "@/lib/look";

const props = defineProps<{ items: Array<{ track: Track; clip: Clip }> }>();
const tl = useTimeline();
const project = useProject();

const single = computed(() => (props.items.length === 1 ? props.items[0]! : null));
const mediaOf = (c: Clip): MediaItem | undefined => project.mediaById.get(mediaIdOf(c));
const tc = (frames: number) => formatTimecode(frames / tl.fps, tl.rate);

/** Clips que suenan: los de audio y los de vídeo con audio sin separar. */
const audioItems = computed(() =>
  props.items.filter(({ track, clip }) => {
    const m = mediaOf(clip);
    if (!m?.info.audio) return false;
    return track.kind === "audio" || !clip.audioDetached;
  }),
);

type Tab = "text" | "fill" | "video" | "color" | "audio";
const tab = ref<Tab>("video");
const hasVideo = computed(() => props.items.some(({ track }) => track.kind === "video"));
const textClip = computed(() => (single.value && textOf(single.value.clip) ? single.value.clip : null));
const fillClip = computed(() => (single.value && fillOf(single.value.clip) ? single.value.clip : null));
const tabs = computed(() => {
  const t: Array<{ id: Tab; label: string }> = [];
  if (textClip.value) t.push({ id: "text", label: "Texto" });
  if (fillClip.value) t.push({ id: "fill", label: "Fondo" });
  if (hasVideo.value) t.push({ id: "video", label: "Vídeo" }, { id: "color", label: "Color" });
  if (audioItems.value.length) t.push({ id: "audio", label: "Audio" });
  return t;
});
watch(
  () => props.items.map((x) => x.clip.id).join(),
  () => {
    if (!tabs.value.some((t) => t.id === tab.value)) tab.value = tabs.value[0]?.id ?? "video";
    if (textClip.value) tab.value = "text";
    if (fillClip.value) tab.value = "fill";
  },
  { immediate: true },
);

// --- Fundidos de audio (segundos ↔ fotogramas) ---
const audioFirst = computed(() => audioItems.value[0]?.clip);
const maxAudioFade = computed(() => Math.min(10, (audioFirst.value?.duration ?? 0) / tl.fps / 2));
function setAudioFade(side: "audioFadeIn" | "audioFadeOut", seconds: number) {
  void tl.edit({ op: "setClipProps", clipIds: audioIds.value, [side]: Math.round(seconds * tl.fps) }, { select: false });
}

const kindIcon = computed(() => {
  const s = single.value;
  if (!s) return Film;
  if (s.track.kind === "audio") return AudioLines;
  if (textOf(s.clip)) return Type;
  if (fillOf(s.clip)) return PaintBucket;
  return mediaOf(s.clip)?.kind === "image" ? ImageIcon : Film;
});

const title = computed(() => {
  const s = single.value;
  if (s) {
    const t = textOf(s.clip);
    if (t) return t.content.split("\n")[0]?.trim() || "Texto";
    if (fillOf(s.clip)) return "Fondo";
    return mediaOf(s.clip)?.name ?? "Clip";
  }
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
  if (m && m.kind !== "image") {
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
const eq = computed<EqPreset | null>(() => {
  const vals = new Set(audioItems.value.map((x) => x.clip.eq ?? "none"));
  return vals.size === 1 ? [...vals][0]! : null;
});
function setEq(id: EqPreset) {
  void tl.edit({ op: "setClipProps", clipIds: audioIds.value, eq: id }, { select: false });
}
const voice = computed<VoiceFx | null>(() => {
  const vals = new Set(audioItems.value.map((x) => x.clip.voice ?? "none"));
  return vals.size === 1 ? [...vals][0]! : null;
});
function setVoice(id: VoiceFx) {
  void tl.edit({ op: "setClipProps", clipIds: audioIds.value, voice: id }, { select: false });
}
const singleAudio = computed(() => (audioItems.value.length === 1 ? audioItems.value[0]!.clip.id : null));

// --- Volumen en decibelios (como en el mezclador) ---
const MIN_DB = -60;
const MAX_DB = 12;
const toDb = (v: number) => (v <= 0 ? -Infinity : 20 * Math.log10(v));
const fromDb = (db: number) => (db <= MIN_DB ? 0 : Math.pow(10, db / 20));

const volume = computed(() => {
  // En el cabezal (si el volumen está animado, el de sus fotogramas clave).
  const vals = audioItems.value.map((x) => tl.volumeAt(x.clip.id, tl.playhead));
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
  const v = fromDb(snapped);
  // Con el volumen animado, el cambio va al fotograma clave del cabezal.
  const keyed = audioItems.value.filter((x) => lookOf(x.clip.look).keyframes.volume.length).map((x) => x.clip.id);
  const fixed = audioIds.value.filter((id) => !keyed.includes(id));
  if (fixed.length) await tl.edit({ op: "setClipProps", clipIds: fixed, volume: v }, { select: false });
  if (keyed.length) await tl.setProps(keyed, { volume: v }, "Volumen");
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

const videoClip = computed(() => {
  const s = single.value ?? props.items.find((x) => x.track.kind === "video") ?? null;
  return s && s.track.kind === "video" && mediaOf(s.clip)?.kind === "video" && !s.clip.freeze ? s.clip : null;
});
const canFreeze = computed(() => !!videoClip.value && tl.playhead >= videoClip.value.start && tl.playhead < clipEnd(videoClip.value));
const busyTool = ref(false);
async function tool(run: () => Promise<void>) {
  busyTool.value = true;
  try {
    await run();
  } finally {
    busyTool.value = false;
  }
}
const LOUDNESS = [
  { lufs: -14, label: "Redes sociales (−14 LUFS)" },
  { lufs: -16, label: "Voz y pódcast (−16 LUFS)" },
  { lufs: -23, label: "Televisión (−23 LUFS)" },
];
const loudness = ref(-16);
const normalize = () => tool(() => flows.normalizeAudio(audioIds.value, loudness.value));
const removeSilences = () => single.value && tool(() => flows.removeSilences(single.value!.clip.id));
const splitScenes = () => videoClip.value && tool(() => flows.splitScenes(videoClip.value!.id));
const beatEvery = ref(1);
const markBeats = () => single.value && tool(() => flows.markBeats(single.value!.clip.id, beatEvery.value));
const duckDb = ref(-12);
const duck = () => single.value && tool(() => flows.duckUnderVoice(single.value!.clip.id, duckDb.value));
const denoiseStrength = ref<DenoiseStrength>("medium");
const denoise = () => single.value && tool(() => flows.denoiseClip(single.value!.clip.id, denoiseStrength.value));
/** Clip de un medio de vídeo o de sonido que se puede invertir. */
const reversible = computed(() => {
  const s = single.value;
  const m = s && mediaOf(s.clip);
  return !!s && !!m && m.kind !== "image" && !s.clip.freeze;
});
const reverse = () => single.value && tool(() => flows.reverseClip(single.value!.clip.id));

const canSplit = computed(() => props.items.some((x) => tl.playhead > x.clip.start && tl.playhead < clipEnd(x.clip)));
const canSeparate = computed(() =>
  props.items.some(({ track, clip }) => track.kind === "video" && !clip.audioDetached && !!mediaOf(clip)?.info.audio),
);

function showInLibrary() {
  const s = single.value;
  if (!s) return;
  project.setScope({ kind: "all" });
  project.select(mediaIdOf(s.clip));
  project.preview(mediaIdOf(s.clip));
  tl.monitor = "source";
}
</script>

<template>
  <div class="clip-inspector">
    <header class="intro">
      <component :is="kindIcon" :size="16" class="kind" />
      <div class="names">
        <h2 class="truncate" :title="title">{{ title }}</h2>
        <button v-if="single && !textClip && !fillClip" type="button" class="link faint" @click="showInLibrary">Ver el medio original</button>
      </div>
    </header>

    <div v-if="tabs.length > 1" class="tabs segmented" role="tablist">
      <button v-for="t in tabs" :key="t.id" type="button" role="tab" :aria-selected="tab === t.id" :aria-pressed="tab === t.id" @click="tab = t.id">{{ t.label }}</button>
    </div>

    <InspectorText v-if="tab === 'text' && textClip" :clip="textClip" />
    <InspectorFill v-if="tab === 'fill' && fillClip" :clip="fillClip" />
    <InspectorColor v-if="tab === 'color'" :items="items" />
    <template v-if="tab === 'video'">
      <InspectorVideo :items="items" />
    </template>

    <template v-if="tab === 'video' || tab === 'text' || tab === 'fill' || !tabs.length">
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
          <KeyButton :clip-id="singleAudio" prop="volume" :value="volume ?? 1" label="Volumen" />
        </div>
        <div class="presets">
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(-6)">−6 dB</button>
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(0)">Original</button>
          <button type="button" class="btn small" :disabled="allMuted" @click="commitVolume(6)">+6 dB</button>
        </div>
        <p class="hint faint">Puedes subirlo hasta +12 dB por encima del original.</p>
      </section>
      <section class="group">
        <h3>Ecualizador</h3>
        <div class="eq-presets" role="radiogroup" aria-label="Ecualización">
          <button
            v-for="p in EQ_PRESETS"
            :key="p.id"
            type="button"
            class="btn small"
            role="radio"
            :aria-checked="eq === p.id"
            :title="p.hint"
            @click="setEq(p.id)"
          >
            {{ p.label }}
          </button>
        </div>
      </section>
      <section class="group">
        <h3>Efectos de voz</h3>
        <div class="eq-presets" role="radiogroup" aria-label="Efecto de voz">
          <button
            v-for="p in VOICE_FX"
            :key="p.id"
            type="button"
            class="btn small"
            role="radio"
            :aria-checked="voice === p.id"
            :title="p.hint"
            @click="setVoice(p.id)"
          >
            {{ p.label }}
          </button>
        </div>
      </section>
      <section class="group tools-audio">
        <h3>Herramientas automáticas</h3>
        <div class="row-tool">
          <select v-model.number="loudness" class="select" aria-label="Sonoridad objetivo">
            <option v-for="l in LOUDNESS" :key="l.lufs" :value="l.lufs">{{ l.label }}</option>
          </select>
          <button type="button" class="btn small" :disabled="busyTool" @click="normalize"><AudioWaveform :size="14" />Normalizar</button>
        </div>
        <button v-if="single" type="button" class="btn small" :disabled="busyTool" @click="removeSilences">
          <ScissorsLineDashed :size="14" />Quitar silencios
        </button>
        <div v-if="single && !single.clip.freeze" class="row-tool">
          <select v-model.number="beatEvery" class="select" aria-label="Cada cuántos pulsos marcar">
            <option :value="1">Cada pulso</option>
            <option :value="2">Cada 2 pulsos</option>
            <option :value="4">Cada compás (4)</option>
            <option :value="8">Cada 2 compases</option>
          </select>
          <button type="button" class="btn small" :disabled="busyTool" title="Pone marcadores en el ritmo de la música para cortar a tiempo" @click="markBeats">
            <Drum :size="14" />Marcar el ritmo
          </button>
        </div>
        <div v-if="single" class="row-tool">
          <select v-model.number="duckDb" class="select" aria-label="Cuánto bajar con la voz">
            <option :value="-6">Bajar −6 dB</option>
            <option :value="-12">Bajar −12 dB</option>
            <option :value="-18">Bajar −18 dB</option>
          </select>
          <button type="button" class="btn small" :disabled="busyTool" title="Para la música: baja su volumen mientras hablan en otras pistas" @click="duck">
            <AudioLines :size="14" />Bajar con la voz
          </button>
        </div>
        <div v-if="single && !single.clip.freeze" class="row-tool">
          <select v-model="denoiseStrength" class="select" aria-label="Intensidad de la reducción de ruido">
            <option value="light">Ruido suave</option>
            <option value="medium">Ruido medio</option>
            <option value="strong">Ruido fuerte</option>
          </select>
          <button
            type="button"
            class="btn small"
            :disabled="busyTool"
            title="Quita el ruido de fondo constante (zumbido, siseo, ventilador). Crea una copia limpia del sonido; el original no cambia"
            @click="denoise"
          >
            <AudioWaveform :size="14" />Reducir ruido
          </button>
        </div>
        <p class="hint faint">Se analiza el sonido en tu equipo. Puedes deshacer el resultado con Ctrl+Z.</p>
      </section>
      <section class="group fades">
        <h3>Fundidos de sonido</h3>
        <SliderField
          label="Entrada"
          :model-value="(audioFirst?.audioFadeIn ?? 0) / tl.fps"
          :min="0"
          :max="Math.max(0.1, maxAudioFade)"
          :step="0.05"
          :neutral="0"
          :decimals="1"
          unit=" s"
          @commit="(v) => setAudioFade('audioFadeIn', v)"
        />
        <SliderField
          label="Salida"
          :model-value="(audioFirst?.audioFadeOut ?? 0) / tl.fps"
          :min="0"
          :max="Math.max(0.1, maxAudioFade)"
          :step="0.05"
          :neutral="0"
          :decimals="1"
          unit=" s"
          @commit="(v) => setAudioFade('audioFadeOut', v)"
        />
      </section>
    </template>

    <section class="group actions">
      <button type="button" class="btn small" :disabled="!canSplit" @click="tl.split()"><Scissors :size="14" />Dividir</button>
      <button v-if="canSeparate" type="button" class="btn small" @click="tl.edit({ op: 'separateAudio', clipIds: ids })"><SquareSplitVertical :size="14" />Separar audio</button>
      <button
        v-if="videoClip"
        type="button"
        class="btn small"
        :disabled="!canFreeze"
        title="Inserta 2 s del fotograma del cabezal como imagen fija"
        @click="tl.edit({ op: 'freezeFrame', clipId: videoClip!.id, frame: tl.playhead, duration: Math.round(2 * tl.fps) })"
      >
        <Snowflake :size="14" />Congelar fotograma
      </button>
      <button v-if="videoClip" type="button" class="btn small" :disabled="busyTool" title="Divide el clip en cada cambio de plano" @click="splitScenes">
        <Wand2 :size="14" />Dividir por planos
      </button>
      <button
        v-if="reversible"
        type="button"
        class="btn small"
        :disabled="busyTool"
        title="Reproduce el clip al revés (imagen y sonido). Crea una copia invertida; el original no cambia"
        @click="reverse"
      >
        <Rewind :size="14" />Invertir
      </button>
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

.fades,
.tools-audio {
  display: grid;
  gap: 8px;
}

.row-tool {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 6px;
}

.row-tool .select {
  height: 26px;
  font-size: var(--fs-12);
}

.tools-audio .btn {
  display: inline-flex;
  align-items: center;
  justify-self: start;
  gap: 6px;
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

.eq-presets {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.eq-presets .btn[aria-checked="true"] {
  color: var(--accent);
  box-shadow: inset 0 0 0 1px var(--accent);
}
</style>
