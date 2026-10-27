<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ChevronLeft, ChevronRight, FlipHorizontal2, FlipVertical2, RotateCcw } from "@lucide/vue";
import type { AnimKind, BlendMode, ChromaKey, Clip, Ease, KeyProp, LookData, MaskShape, SpeedPreset, Track } from "@/lib/types";
import { curveRange as rangeOf, SPEED_PRESETS } from "@/lib/speed";
import SpeedCurveGraph from "./SpeedCurveGraph.vue";
import { ANIMATIONS, CLIP_EFFECTS, BLEND_MODES, chromaParams, DEFAULT_CHROMA, DEFAULT_MASK, keyAt, lookOf, NEUTRAL_TRANSFORM, opacityAt, transformAt, upsertKey } from "@/lib/look";
import { mediaIdOf, textOf } from "@/lib/timeline";
import { formatTimecode } from "@/lib/timecode";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import SliderField from "./SliderField.vue";
import KeyButton from "./KeyButton.vue";

const props = defineProps<{ items: Array<{ track: Track; clip: Clip }> }>();
const tl = useTimeline();
const project = useProject();

/** Clips visuales de la selección (los de pistas de vídeo). */
const visual = computed(() => props.items.filter((x) => x.track.kind === "video"));
const ids = computed(() => visual.value.map((x) => x.clip.id));
const first = computed(() => visual.value[0]?.clip);
const look = computed(() => lookOf(first.value?.look));
const isText = computed(() => visual.value.every((x) => !!textOf(x.clip)));
/** Todos los clips vienen de un medio (encuadre y croma solo tienen sentido en ellos). */
const isMedia = computed(() => visual.value.every((x) => x.clip.source.type === "media"));
const speedable = computed(() =>
  props.items.filter(({ clip }) => {
    const m = project.mediaById.get(mediaIdOf(clip));
    return !!m && m.kind !== "image";
  }),
);

const preview = (patch: LookData) => tl.previewLook(ids.value, patch);
const commit = (patch: LookData, label: string) => tl.updateLook(ids.value, patch, label);

// --- Propiedades animables ---
/** Solo con un clip seleccionado se pueden poner fotogramas clave. */
const single = computed(() => (visual.value.length === 1 ? visual.value[0]!.clip.id : null));
/** Fotograma del cabezal dentro del clip (limitado al clip, para mostrar valores). */
const local = computed(() => {
  const c = first.value;
  return c ? Math.min(Math.max(0, tl.playhead - c.start), c.duration - 1) : 0;
});
const tf = computed(() => transformAt(look.value, local.value));
const opacityNow = computed(() => opacityAt(look.value, local.value));
const previewProp = (prop: KeyProp, v: number) => tl.previewProps(ids.value, { [prop]: v });
const commitProp = (prop: KeyProp, v: number, label: string) => tl.setProps(ids.value, { [prop]: v }, label);
const VISUAL_PROPS = ["x", "y", "scale", "rotation", "opacity"] as const;
const animated = computed(() => VISUAL_PROPS.some((p) => look.value.keyframes[p].length > 0));
/** Fotogramas clave (de cualquier propiedad) en el cabezal. */
const keysHere = computed(() => {
  const f = single.value ? tl.localFrame(single.value) : null;
  if (f == null) return [];
  return VISUAL_PROPS.map((p) => ({ prop: p, key: keyAt(look.value.keyframes[p], f) })).filter((x) => !!x.key);
});
const easeHere = computed<Ease | "mixed" | null>(() => {
  const eases = new Set(keysHere.value.map((x) => x.key!.ease ?? "smooth"));
  return eases.size === 0 ? null : eases.size === 1 ? [...eases][0]! : "mixed";
});
function setEase(ease: Ease) {
  const f = single.value ? tl.localFrame(single.value) : null;
  if (f == null || !keysHere.value.length) return;
  const keyframes: LookData["keyframes"] = {};
  for (const { prop, key } of keysHere.value) keyframes[prop] = upsertKey(look.value.keyframes[prop], f, key!.value, ease);
  void commit({ keyframes }, "Curva de animación");
}

// --- Efecto de vídeo ---
function setEffect(kind: string) {
  const e = CLIP_EFFECTS.find((x) => x.kind === kind);
  const cur = look.value.effect;
  void commit({ effect: e ? { kind: e.kind, intensity: cur?.intensity ?? 0.8, speed: cur?.speed ?? 1 } : null }, e ? `Efecto: ${e.label}` : "Quitar efecto");
}

// --- Velocidad ---
const SPEEDS = [0.25, 0.5, 1, 1.5, 2, 4];
const speed = computed(() => speedable.value[0]?.clip.speed ?? 1);
async function setSpeed(v: number) {
  const s = Math.round(v * 100) / 100;
  await tl.edit({ op: "setSpeed", clipIds: speedable.value.map((x) => x.clip.id), speed: s }, { select: false });
}
const speedDuration = computed(() => {
  const c = speedable.value[0]?.clip;
  return c ? formatTimecode(c.duration / tl.fps, tl.rate) : "";
});
/** Clips a los que se puede poner curva (los congelados no avanzan). */
const curvable = computed(() => speedable.value.filter((x) => !x.clip.freeze));
const curve = computed(() => curvable.value[0]?.clip.speedCurve ?? null);
async function setCurve(preset: SpeedPreset | null) {
  await tl.edit({ op: "setSpeedCurve", clipIds: curvable.value.map((x) => x.clip.id), preset }, { select: false });
}
/** Cabezal dentro del primer clip con curva (0–1), para marcarlo en el dibujo. */
const curveAt = computed(() => {
  const c = curvable.value[0]?.clip;
  if (!c || !c.speedCurve || tl.playhead < c.start || tl.playhead >= c.start + c.duration) return null;
  return (tl.playhead - c.start + 0.5) / c.duration;
});
const fmtSpeed = (v: number) => (v >= 10 ? v.toFixed(0) : v.toFixed(v >= 1 ? 1 : 2)).replace(".", ",");
/** Velocidades mínima y máxima del clip con su curva. */
const curveRange = computed(() => {
  const c = curvable.value[0]?.clip;
  if (!c?.speedCurve) return "";
  const [lo, hi] = rangeOf(c.speedCurve);
  return `${fmtSpeed(lo * c.speed)}× – ${fmtSpeed(hi * c.speed)}×`;
});
/** Velocidades medias que admite la curva (de 0,05× a 32× en su punto más lento y más rápido). */
const speedLimits = computed<[number, number]>(() => {
  let [lo, hi] = [0.1, 16];
  for (const { clip } of curvable.value) {
    if (!clip.speedCurve) continue;
    const [a, b] = rangeOf(clip.speedCurve);
    lo = Math.max(lo, 0.05 / a);
    hi = Math.min(hi, 32 / b);
  }
  return [lo, hi];
});
const speedAllowed = (s: number) => s >= speedLimits.value[0] - 1e-9 && s <= speedLimits.value[1] + 1e-9;

// --- Duraciones en segundos ↔ fotogramas ---
const secToFrames = (s: number) => Math.round(s * tl.fps);
const framesToSec = (f: number) => f / tl.fps;
const maxFade = computed(() => Math.min(10, (first.value?.duration ?? 0) / tl.fps / 2));

const animIn = ref<AnimKind>("none");
const animOut = ref<AnimKind>("none");
watch(
  look,
  (l) => {
    animIn.value = l.animIn.kind;
    animOut.value = l.animOut.kind;
  },
  { immediate: true },
);

function setAnim(side: "animIn" | "animOut", kind: AnimKind) {
  const cur = look.value[side];
  const frames = kind === "none" ? 0 : cur.frames || Math.round(tl.fps * (kind === "kenBurns" ? 1 : 0.5));
  void commit({ [side]: { kind, frames } }, kind === "none" ? "Quitar animación" : "Animación");
}

const mask = computed(() => look.value.mask);
// Solo se envía lo que cambia: con varios clips seleccionados, cada uno conserva lo demás.
function setMaskShape(shape: MaskShape) {
  if (shape === "none") void commit({ mask: null } as unknown as LookData, "Quitar máscara");
  else void commit({ mask: { shape } }, "Máscara");
}
const previewMask = (p: Partial<typeof DEFAULT_MASK>) => preview({ mask: p });
const commitMask = (p: Partial<typeof DEFAULT_MASK>) => commit({ mask: p }, "Máscara");

// --- Recorte ---
const crop = computed(() => look.value.crop);
const cropped = computed(() => crop.value.left + crop.value.top + crop.value.right + crop.value.bottom > 0);
type CropSide = "left" | "top" | "right" | "bottom";
const OPPOSITE: Record<CropSide, CropSide> = { left: "right", right: "left", top: "bottom", bottom: "top" };
/** Lo máximo que se puede recortar de un lado sin dejar el clip sin imagen. */
const cropMax = (side: CropSide) => Math.max(0, 0.95 - crop.value[OPPOSITE[side]]);
const previewCrop = (side: CropSide, v: number) => preview({ crop: { [side]: Math.min(v, cropMax(side)) } });
const commitCrop = (side: CropSide, v: number) => commit({ crop: { [side]: Math.min(v, cropMax(side)) } }, "Recortar");

// --- Fusión y clave de color ---
const chroma = computed(() => look.value.chroma);
const CHROMA_PRESETS = [
  { label: "Verde", color: "#00ff00" },
  { label: "Azul", color: "#0047bb" },
];
function setChroma(on: boolean) {
  if (on) void commit({ chroma: { ...DEFAULT_CHROMA } }, "Quitar fondo de color");
  else void commit({ chroma: null }, "Quitar la clave de color");
}
const previewChroma = (p: Partial<ChromaKey>) => preview({ chroma: p });
const commitChroma = (p: Partial<ChromaKey>) => commit({ chroma: p }, "Clave de color");
function pickChromaColor(color: string) {
  if (!chromaParams({ ...DEFAULT_CHROMA, color })) return; // un gris no tiene color que quitar
  void commitChroma({ color });
}
const chromaGray = computed(() => !!chroma.value && !chromaParams(chroma.value));

const transformChanged = computed(() => JSON.stringify(look.value.transform) !== JSON.stringify(NEUTRAL_TRANSFORM) || look.value.opacity !== 1 || animated.value);
function resetComposition() {
  void commit({ transform: { ...NEUTRAL_TRANSFORM }, opacity: 1, keyframes: { x: [], y: [], scale: [], rotation: [], opacity: [] } }, "Restablecer composición");
}
</script>

<template>
  <div v-if="first" class="video-panel">
    <section class="group">
      <header class="g-head">
        <h3>Composición</h3>
        <button v-if="transformChanged" type="button" class="link" @click="resetComposition">
          <RotateCcw :size="12" />Restablecer
        </button>
      </header>
      <div v-if="isMedia" class="row">
        <span class="row-label">Encuadre</span>
        <div class="segmented fit" role="radiogroup" aria-label="Encuadre">
          <button type="button" :aria-pressed="look.fit === 'contain'" title="Entero, con bandas si hace falta" @click="commit({ fit: 'contain' }, 'Encuadre')">Ajustar</button>
          <button type="button" :aria-pressed="look.fit === 'cover'" title="Llena el cuadro recortando los bordes" @click="commit({ fit: 'cover' }, 'Encuadre')">Rellenar</button>
          <button type="button" :aria-pressed="look.fit === 'stretch'" title="Llena el cuadro deformando la imagen" @click="commit({ fit: 'stretch' }, 'Encuadre')">Estirar</button>
        </div>
      </div>
      <SliderField
        label="Posición X"
        :model-value="tf.x"
        :min="-1"
        :max="1"
        :step="0.001"
        :neutral="0"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => previewProp('x', v)"
        @commit="(v) => commitProp('x', v, 'Mover en el cuadro')"
      >
        <template #key><KeyButton :clip-id="single" prop="x" :value="tf.x" label="Posición X" /></template>
      </SliderField>
      <SliderField
        label="Posición Y"
        :model-value="tf.y"
        :min="-1"
        :max="1"
        :step="0.001"
        :neutral="0"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => previewProp('y', v)"
        @commit="(v) => commitProp('y', v, 'Mover en el cuadro')"
      >
        <template #key><KeyButton :clip-id="single" prop="y" :value="tf.y" label="Posición Y" /></template>
      </SliderField>
      <SliderField
        label="Escala"
        :model-value="tf.scale"
        :min="0.05"
        :max="5"
        :step="0.01"
        :neutral="1"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => previewProp('scale', v)"
        @commit="(v) => commitProp('scale', v, 'Escalar')"
      >
        <template #key><KeyButton :clip-id="single" prop="scale" :value="tf.scale" label="Escala" /></template>
      </SliderField>
      <SliderField
        label="Rotación"
        :model-value="tf.rotation"
        :min="-180"
        :max="180"
        :step="0.5"
        :neutral="0"
        :decimals="1"
        unit="°"
        @preview="(v) => previewProp('rotation', v)"
        @commit="(v) => commitProp('rotation', v, 'Girar')"
      >
        <template #key><KeyButton :clip-id="single" prop="rotation" :value="tf.rotation" label="Rotación" /></template>
      </SliderField>
      <SliderField
        label="Opacidad"
        :model-value="opacityNow"
        :min="0"
        :max="1"
        :step="0.01"
        :neutral="1"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => previewProp('opacity', v)"
        @commit="(v) => commitProp('opacity', v, 'Opacidad')"
      >
        <template #key><KeyButton :clip-id="single" prop="opacity" :value="opacityNow" label="Opacidad" /></template>
      </SliderField>
      <div v-if="single && animated" class="row keys-row">
        <span class="row-label" title="Fotogramas clave">Claves</span>
        <div class="keys-nav">
          <button type="button" class="btn small icon" title="Fotograma clave anterior" aria-label="Fotograma clave anterior" @click="tl.jumpKey(single!, -1)"><ChevronLeft :size="14" /></button>
          <button type="button" class="btn small icon" title="Fotograma clave siguiente" aria-label="Fotograma clave siguiente" @click="tl.jumpKey(single!, 1)"><ChevronRight :size="14" /></button>
          <select
            v-if="easeHere"
            class="select"
            aria-label="Curva hasta el siguiente fotograma clave"
            title="Cómo se llega desde este fotograma clave al siguiente"
            :value="easeHere"
            @change="setEase(($event.target as HTMLSelectElement).value as Ease)"
          >
            <option v-if="easeHere === 'mixed'" value="mixed" disabled>Varias curvas</option>
            <option value="smooth">Suave</option>
            <option value="linear">Lineal</option>
            <option value="hold">Mantener</option>
          </select>
        </div>
      </div>
      <div class="row">
        <span class="row-label">Voltear</span>
        <div class="flips">
          <button type="button" class="btn small" :aria-pressed="look.transform.flipH" @click="commit({ transform: { flipH: !look.transform.flipH } }, 'Voltear')">
            <FlipHorizontal2 :size="14" />Horizontal
          </button>
          <button type="button" class="btn small" :aria-pressed="look.transform.flipV" @click="commit({ transform: { flipV: !look.transform.flipV } }, 'Voltear')">
            <FlipVertical2 :size="14" />Vertical
          </button>
        </div>
      </div>
      <p class="hint faint">También puedes arrastrar el clip en el monitor, y tirar de sus esquinas o del círculo superior. Pulsa el rombo de una propiedad para animarla: cada cambio en otro punto del clip crea un fotograma clave.</p>
    </section>

    <section v-if="!isText" class="group">
      <header class="g-head">
        <h3>Recortar</h3>
        <button v-if="cropped" type="button" class="link" @click="commit({ crop: { left: 0, top: 0, right: 0, bottom: 0 } }, 'Quitar el recorte')">
          <RotateCcw :size="12" />Restablecer
        </button>
      </header>
      <SliderField label="Izquierda" :model-value="crop.left" :min="0" :max="0.95" :step="0.005" :neutral="0" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewCrop('left', v)" @commit="(v) => commitCrop('left', v)" />
      <SliderField label="Derecha" :model-value="crop.right" :min="0" :max="0.95" :step="0.005" :neutral="0" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewCrop('right', v)" @commit="(v) => commitCrop('right', v)" />
      <SliderField label="Arriba" :model-value="crop.top" :min="0" :max="0.95" :step="0.005" :neutral="0" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewCrop('top', v)" @commit="(v) => commitCrop('top', v)" />
      <SliderField label="Abajo" :model-value="crop.bottom" :min="0" :max="0.95" :step="0.005" :neutral="0" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewCrop('bottom', v)" @commit="(v) => commitCrop('bottom', v)" />
    </section>

    <section class="group">
      <h3>Fusión</h3>
      <div class="row">
        <span class="row-label">Modo</span>
        <select
          class="select"
          aria-label="Modo de fusión"
          title="Cómo se mezcla el clip con lo que tiene debajo"
          :value="look.blend"
          @change="commit({ blend: ($event.target as HTMLSelectElement).value as BlendMode }, 'Modo de fusión')"
        >
          <option v-for="b in BLEND_MODES" :key="b.mode" :value="b.mode">{{ b.label }}</option>
        </select>
      </div>
      <template v-if="isMedia">
        <label class="row">
          <span class="row-label">Croma</span>
          <span class="chroma-toggle">
            <input type="checkbox" class="switch" :checked="!!chroma" aria-label="Quitar un fondo de color (croma)" @change="setChroma(($event.target as HTMLInputElement).checked)" />
            <span class="faint">Quitar un fondo verde o azul</span>
          </span>
        </label>
        <template v-if="chroma">
          <div class="row">
            <span class="row-label">Color</span>
            <div class="chroma-colors">
              <button
                v-for="p in CHROMA_PRESETS"
                :key="p.color"
                type="button"
                class="btn small"
                :aria-pressed="chroma.color.toLowerCase() === p.color"
                @click="pickChromaColor(p.color)"
              >
                <span class="swatch" :style="{ background: p.color }" />{{ p.label }}
              </button>
              <input type="color" class="color-input" :value="chroma.color" aria-label="Elegir el color que se quita" title="Elegir otro color" @change="pickChromaColor(($event.target as HTMLInputElement).value)" />
            </div>
          </div>
          <p v-if="chromaGray" class="hint bad">Ese color es gris: elige uno con color (verde, azul…).</p>
          <SliderField label="Tolerancia" :model-value="chroma.similarity" :min="0" :max="1" :step="0.01" :neutral="DEFAULT_CHROMA.similarity" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewChroma({ similarity: v })" @commit="(v) => commitChroma({ similarity: v })" />
          <SliderField label="Borde suave" :model-value="chroma.softness" :min="0" :max="0.5" :step="0.01" :neutral="DEFAULT_CHROMA.softness" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewChroma({ softness: v })" @commit="(v) => commitChroma({ softness: v })" />
          <SliderField label="Quitar reflejo" :model-value="chroma.spill" :min="0" :max="1" :step="0.01" :neutral="DEFAULT_CHROMA.spill" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewChroma({ spill: v })" @commit="(v) => commitChroma({ spill: v })" />
        </template>
      </template>
    </section>

    <section class="group">
      <h3>Máscara</h3>
      <div class="segmented fit" role="radiogroup" aria-label="Forma de la máscara">
        <button type="button" :aria-pressed="mask.shape === 'none'" @click="setMaskShape('none')">Ninguna</button>
        <button type="button" :aria-pressed="mask.shape === 'rectangle'" @click="setMaskShape('rectangle')">Rectángulo</button>
        <button type="button" :aria-pressed="mask.shape === 'ellipse'" @click="setMaskShape('ellipse')">Elipse</button>
      </div>
      <template v-if="mask.shape !== 'none'">
        <SliderField label="Centro X" :model-value="mask.cx" :min="0" :max="1" :step="0.005" :neutral="0.5" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewMask({ cx: v })" @commit="(v) => commitMask({ cx: v })" />
        <SliderField label="Centro Y" :model-value="mask.cy" :min="0" :max="1" :step="0.005" :neutral="0.5" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewMask({ cy: v })" @commit="(v) => commitMask({ cy: v })" />
        <SliderField label="Ancho" :model-value="mask.width" :min="0.02" :max="1.5" :step="0.005" :neutral="0.6" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewMask({ width: v })" @commit="(v) => commitMask({ width: v })" />
        <SliderField label="Alto" :model-value="mask.height" :min="0.02" :max="1.5" :step="0.005" :neutral="0.6" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewMask({ height: v })" @commit="(v) => commitMask({ height: v })" />
        <SliderField label="Suavizado" :model-value="mask.feather" :min="0" :max="1" :step="0.01" :neutral="0.1" :to-display="(v) => v * 100" :from-display="(v) => v / 100" unit=" %" @preview="(v) => previewMask({ feather: v })" @commit="(v) => commitMask({ feather: v })" />
        <label class="row">
          <span class="row-label">Invertir</span>
          <input type="checkbox" class="switch" :checked="mask.invert" @change="commitMask({ invert: ($event.target as HTMLInputElement).checked })" />
        </label>
      </template>
    </section>

    <section v-if="speedable.length" class="group">
      <h3>Velocidad</h3>
      <div class="segmented speeds" role="radiogroup" aria-label="Velocidad">
        <button
          v-for="s in SPEEDS"
          :key="s"
          type="button"
          class="num"
          :aria-pressed="Math.abs(speed - s) < 0.001"
          :disabled="!speedAllowed(s)"
          :title="speedAllowed(s) ? undefined : 'Con esta curva, el clip iría demasiado lento o demasiado rápido'"
          @click="setSpeed(s)"
        >
          {{ String(s).replace(".", ",") }}×
        </button>
      </div>
      <SliderField
        label="Personalizada"
        :model-value="Math.log2(speed)"
        :min="Math.log2(speedLimits[0])"
        :max="Math.log2(speedLimits[1])"
        :step="0.01"
        :neutral="0"
        :to-display="(v) => Math.pow(2, v)"
        :from-display="(v) => Math.log2(Math.min(speedLimits[1], Math.max(speedLimits[0], v)))"
        :decimals="2"
        unit="×"
        @commit="(v) => setSpeed(Math.pow(2, v))"
      />
      <template v-if="curvable.length">
        <div class="g-head">
          <span class="row-label">Curva</span>
          <button v-if="curve" type="button" class="link" @click="setCurve(null)"><RotateCcw :size="11" /> Quitar</button>
        </div>
        <div class="curves" role="radiogroup" aria-label="Curva de velocidad">
          <button
            v-for="p in SPEED_PRESETS"
            :key="p.kind"
            type="button"
            class="curve"
            role="radio"
            :aria-checked="curve?.preset === p.kind"
            :title="p.hint"
            @click="setCurve(p.kind)"
          >
            <SpeedCurveGraph :curve="{ preset: p.kind }" />
            <span>{{ p.label }}</span>
          </button>
        </div>
        <div v-if="curve" class="curve-now">
          <SpeedCurveGraph :curve="curve" :at="curveAt" :width="252" :height="44" />
          <p class="hint faint num">De {{ curveRange }} (media {{ fmtSpeed(speed) }}×). El tono sube y baja con la velocidad.</p>
        </div>
      </template>
      <p class="hint faint num">Duración resultante: {{ speedDuration }}.{{ curve ? "" : " El sonido mantiene su tono." }}</p>
    </section>

    <section class="group">
      <h3>Fundidos</h3>
      <SliderField
        label="Entrada"
        :model-value="framesToSec(look.fadeIn)"
        :min="0"
        :max="Math.max(0.1, maxFade)"
        :step="0.05"
        :neutral="0"
        :decimals="1"
        unit=" s"
        @commit="(v) => commit({ fadeIn: secToFrames(v) }, 'Fundido de entrada')"
      />
      <SliderField
        label="Salida"
        :model-value="framesToSec(look.fadeOut)"
        :min="0"
        :max="Math.max(0.1, maxFade)"
        :step="0.05"
        :neutral="0"
        :decimals="1"
        unit=" s"
        @commit="(v) => commit({ fadeOut: secToFrames(v) }, 'Fundido de salida')"
      />
    </section>

    <section class="group">
      <h3>Animación</h3>
      <div class="row">
        <span class="row-label">Al entrar</span>
        <select v-model="animIn" class="select" aria-label="Animación de entrada" @change="setAnim('animIn', animIn)">
          <option v-for="a in ANIMATIONS" :key="a.kind" :value="a.kind">{{ a.label }}</option>
        </select>
      </div>
      <SliderField
        v-if="look.animIn.kind !== 'none' && look.animIn.kind !== 'kenBurns'"
        label="Duración"
        :model-value="framesToSec(look.animIn.frames)"
        :min="0.1"
        :max="Math.max(0.2, maxFade)"
        :step="0.05"
        :decimals="1"
        unit=" s"
        @commit="(v) => commit({ animIn: { frames: secToFrames(v) } }, 'Animación')"
      />
      <div class="row">
        <span class="row-label">Al salir</span>
        <select v-model="animOut" class="select" aria-label="Animación de salida" @change="setAnim('animOut', animOut)">
          <option v-for="a in ANIMATIONS.filter((x) => x.kind !== 'kenBurns')" :key="a.kind" :value="a.kind">{{ a.label }}</option>
        </select>
      </div>
      <SliderField
        v-if="look.animOut.kind !== 'none'"
        label="Duración"
        :model-value="framesToSec(look.animOut.frames)"
        :min="0.1"
        :max="Math.max(0.2, maxFade)"
        :step="0.05"
        :decimals="1"
        unit=" s"
        @commit="(v) => commit({ animOut: { frames: secToFrames(v) } }, 'Animación')"
      />
    </section>

    <section class="group">
      <h3>Efecto</h3>
      <div class="row">
        <span class="row-label">Tipo</span>
        <select class="select" aria-label="Efecto de vídeo" :value="look.effect?.kind ?? ''" @change="setEffect(($event.target as HTMLSelectElement).value)">
          <option value="">Sin efecto</option>
          <option v-for="e in CLIP_EFFECTS" :key="e.kind" :value="e.kind" :title="e.hint">{{ e.label }}</option>
        </select>
      </div>
      <template v-if="look.effect">
        <SliderField
          label="Intensidad"
          :model-value="look.effect.intensity"
          :min="0"
          :max="1"
          :step="0.01"
          :neutral="0.8"
          :to-display="(v) => v * 100"
          :from-display="(v) => v / 100"
          unit=" %"
          @preview="(v) => preview({ effect: { ...look.effect!, intensity: v } })"
          @commit="(v) => commit({ effect: { ...look.effect!, intensity: v } }, 'Intensidad del efecto')"
        />
        <SliderField
          label="Rapidez"
          :model-value="Math.log2(look.effect.speed)"
          :min="-2"
          :max="2"
          :step="0.01"
          :neutral="0"
          :to-display="(v) => Math.pow(2, v)"
          :from-display="(v) => Math.log2(Math.min(4, Math.max(0.25, v)))"
          :decimals="2"
          unit="×"
          @preview="(v) => preview({ effect: { ...look.effect!, speed: Math.pow(2, v) } })"
          @commit="(v) => commit({ effect: { ...look.effect!, speed: Math.round(Math.pow(2, v) * 100) / 100 } }, 'Rapidez del efecto')"
        />
      </template>
      <p class="hint faint">Dura todo el clip y se suma a la animación y a las transiciones.</p>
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

.g-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-3);
  font-size: var(--fs-11);
  cursor: pointer;
}

.link:hover {
  color: var(--accent);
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

.fit,
.speeds {
  display: flex;
}

.fit button,
.speeds button {
  flex: 1;
  padding-inline: 4px;
}

.flips {
  display: flex;
  gap: 6px;
}

.curves {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 4px;
}

.curve {
  display: grid;
  grid-template-rows: auto 1fr;
  align-items: center;
  justify-items: center;
  gap: 3px;
  padding: 5px 2px 4px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--panel-2);
  color: var(--text-2);
  font-size: var(--fs-11);
  cursor: pointer;
}

.curve span {
  max-width: 100%;
  line-height: 1.15;
  text-align: center;
}

.curve:hover {
  color: var(--text);
  border-color: var(--text-3);
}

.curve[aria-checked="true"] {
  color: var(--accent);
  border-color: var(--accent);
}

.curve-now {
  display: grid;
  gap: 4px;
}

.curve-now :deep(svg) {
  width: 100%;
  height: auto;
}

.flips .btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.flips .btn[aria-pressed="true"] {
  color: var(--accent);
  box-shadow: inset 0 0 0 1px var(--accent);
}

.select {
  height: 26px;
  font-size: var(--fs-12);
}

.chroma-toggle {
  display: flex;
  align-items: center;
  gap: 8px;
}

.chroma-colors {
  display: flex;
  align-items: center;
  gap: 6px;
}

.chroma-colors .btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.chroma-colors .btn[aria-pressed="true"] {
  box-shadow: inset 0 0 0 1px var(--accent);
}

.swatch {
  width: 10px;
  height: 10px;
  border-radius: 3px;
  box-shadow: 0 0 0 1px rgb(255 255 255 / 0.3);
}

.color-input {
  width: 30px;
  height: 24px;
  padding: 0;
  border: 0;
  background: none;
  cursor: pointer;
}

.hint.bad {
  color: var(--danger, #ff6b6b);
}

.keys-nav {
  display: flex;
  align-items: center;
  gap: 4px;
}

.keys-nav .icon {
  display: grid;
  place-items: center;
  width: 26px;
  padding: 0;
}

.keys-nav .select {
  flex: 1;
  min-width: 0;
}

.hint {
  font-size: var(--fs-11);
  line-height: 1.4;
}
</style>
