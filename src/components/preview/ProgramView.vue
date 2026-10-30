<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Unlink } from "@lucide/vue";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { usePlayback } from "@/stores/playback";
import { useJobs } from "@/stores/jobs";
import { speedAt } from "@/lib/speed";
import { audibleClipsAt, audioFadeGain, clipEnd, fillOf, mediaIdOf, sourceSecondsAt, textOf, visualItems, windowProgress, type VisualItem } from "@/lib/timeline";
import { applyEffect, softMaskCss, wheelApply, wheelsNeutral, wheelsOf } from "@/lib/look";
import { animate, BLEND_CSS, fillCss, glowCss, type Glow, revealProgress, revealRects, chromaParams, colorMatrix, evalKeys, fitSize, hasColor, lookOf, maskImage, matrixValues, mergeLook, opacityAt, polygonsPath, transformAt, transitionFrame } from "@/lib/look";
import { displaySize } from "@/lib/format";
import { textPreview } from "@/lib/textPreviews";
import { mediaErrorReason, pickSource } from "@/lib/mediaSource";
import { resumeAudio, setElementEq, setElementVoice, setElementGain } from "@/lib/audioGraph";
import { eqFilters } from "@/lib/audioFx";
import { logError } from "@/lib/log";
import * as flows from "@/lib/workflows";
import type { Clip, Look, MediaItem, Uuid } from "@/lib/types";
import type { GlLook } from "@/lib/chromaGl";
import { lutFor } from "@/lib/lutCache";
import TransformOverlay from "./TransformOverlay.vue";
import PooledMedia from "./PooledMedia.vue";
import KeyedImage from "./KeyedImage.vue";
import type { LayerView, Slot } from "./programTypes";

// Reproduce la línea de tiempo. Cada clip visible (o que suena) tiene su propio
// elemento; los próximos se precargan ya colocados en su punto de entrada para
// que los cortes no den saltos. Un reloj maestro avanza el cabezal y corrige la
// deriva de cada elemento. El aspecto de cada capa (encuadre, transformación,
// color, animaciones, transiciones) se calcula con las mismas fórmulas que la
// exportación (lib/look.ts ↔ render/layer.rs).

const props = defineProps<{ zoom: "fit" | "fill" | "actual"; safeAreas: boolean }>();

const tl = useTimeline();
const project = useProject();
const playback = usePlayback();
const jobs = useJobs();

const stage = ref<HTMLElement | null>(null);
const stageSize = ref({ w: 0, h: 0 });
const elements = new Map<Uuid, HTMLMediaElement>();

const settings = computed(() => project.project!.settings);
const media = computed(() => project.mediaById as Map<Uuid, MediaItem>);
const LOOKAHEAD_S = 2;

/** Rectángulo del fotograma del proyecto dentro del escenario. */
const frame = computed(() => {
  const { w: sw, h: sh } = stageSize.value;
  const { width: w, height: h } = settings.value;
  if (!sw || !sh) return null;
  const scale = props.zoom === "fit" ? Math.min(sw / w, sh / h) : props.zoom === "fill" ? Math.max(sw / w, sh / h) : 1 / (window.devicePixelRatio || 1);
  const fw = w * scale;
  const fh = h * scale;
  return { left: (sw - fw) / 2, top: (sh - fh) / 2, width: fw, height: fh, scale };
});
defineExpose({ frame });

/** Altura con la que se rasterizan los textos (la del proyecto, para que se vean nítidos). */
const textHeight = computed(() => Math.min(2160, settings.value.height));

const visuals = computed(() => visualItems(tl.timeline));

/** Elementos necesarios en el fotograma actual (activos y precargados). */
const slots = computed<Slot[]>(() => {
  const t = tl.timeline;
  const f = tl.playhead;
  const ahead = Math.round(LOOKAHEAD_S * tl.fps);
  const out = new Map<Uuid, Slot>();
  const make = (clip: Clip, visual: VisualItem | null, audioOnly: boolean): Slot | null => {
    if (fillOf(clip)) {
      return { clip, mediaId: "", kind: "fill", visual, visible: false, audible: false, trackGain: 1, audio: null, src: null, proxy: false, offline: false, preparing: false };
    }
    if (textOf(clip)) {
      return { clip, mediaId: "", kind: "text", visual, visible: false, audible: false, trackGain: 1, audio: null, src: null, proxy: false, offline: false, preparing: false };
    }
    const m = media.value.get(mediaIdOf(clip));
    if (!m) return null;
    const rt = project.runtime[m.id];
    const src = pickSource(m, rt, { preferProxy: playback.preferProxy, nativeFailed: playback.nativeFailed });
    return {
      clip,
      mediaId: m.id,
      kind: audioOnly ? "audio" : m.kind === "image" ? "image" : "video",
      visual,
      visible: false,
      audible: false,
      trackGain: 1,
      audio: null,
      src: src?.url ?? null,
      proxy: src?.proxy ?? false,
      offline: !rt?.online,
      preparing: !src && !!rt?.online && !!jobs.forMedia(m.id, "proxy"),
    };
  };
  for (const v of visuals.value) {
    const active = f >= v.from && f < v.to;
    if (!active && !(v.from > f && v.from <= f + ahead)) continue;
    const s = make(v.clip, v, false);
    if (!s) continue;
    s.visible = active;
    out.set(v.clip.id, s);
  }
  // Lo que suena ahora y, en las pistas de audio, lo que empieza pronto (precarga).
  for (const a of audibleClipsAt(t, f, media.value, ahead)) {
    const now = f >= a.from;
    if (!now && a.track.kind !== "audio") continue;
    const existing = out.get(a.clip.id);
    const s = existing ?? make(a.clip, null, true);
    if (!s) continue;
    s.audible = now;
    s.trackGain = a.track.volume ?? 1;
    if (a.track.kind === "audio") s.audio = { from: a.from, to: a.to, xIn: a.xIn, xOut: a.xOut };
    if (!existing) out.set(a.clip.id, s);
  }
  return [...out.values()];
});

const visibleLayers = computed(() => slots.value.filter((s) => s.visible && s.kind !== "audio"));
const missingLayer = computed(() => visibleLayers.value.find((s) => s.kind !== "text" && s.kind !== "fill" && (s.offline || (!s.src && !s.preparing))));
const preparingLayer = computed(() => visibleLayers.value.find((s) => s.preparing));

function bind(id: Uuid, el: unknown) {
  if (el instanceof HTMLMediaElement) elements.set(id, el);
  else elements.delete(id);
}

// --- Aspecto de cada capa ---

function layerView(slot: Slot, f: number, fw: number, fh: number): LayerView | null {
  const v = slot.visual!;
  const clip = slot.clip;
  const patch = tl.lookPreview?.[clip.id];
  const look = lookOf(patch ? mergeLook(clip.look, patch) : clip.look);
  let base: [number, number];
  let textUrl: string | null = null;
  let revealPoly: LayerView["revealPoly"] = null;
  if (slot.kind === "text") {
    const spec = textOf(clip)!;
    const t = textPreview(spec, textHeight.value, clip.id);
    if (!t) return null;
    textUrl = t.url;
    // Aparición: solo las zonas de los caracteres que ya se ven (en coordenadas de la imagen).
    const p = revealProgress(spec.reveal, f - clip.start);
    if (p != null && spec.reveal) {
      const rects = revealRects(t.units ?? [], spec.reveal.kind, p);
      revealPoly = { id: `rv-${clip.id}`, d: polygonsPath(rects.map(([x0, y0, x1, y1]) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]])) };
    }
    base = [(t.width / t.frameHeight) * fh, (t.height / t.frameHeight) * fh];
  } else if (slot.kind === "fill") {
    // Los fondos ocupan el cuadro entero.
    base = [fw, fh];
  } else {
    const vi = media.value.get(slot.mediaId)?.info.video;
    if (!vi) return null;
    base = fitSize(displaySize(vi), [fw, fh], look.fit);
  }
  const local = f - clip.start;
  const st = animate(local, clip.duration, look);
  if (look.effect) applyEffect(st, look.effect, (local + 0.5) / tl.fps);
  const tr = transformAt(look, local);
  let opacity = opacityAt(look, local) * st.opacity;
  let { dx, dy, scale: k } = st;
  // Las animaciones de entrada y salida usan las mismas piezas que las transiciones.
  let rot = st.rotation;
  let blurOut = 0;
  let blurIn = 0;
  // Estirado, desenfoque de movimiento, separación de colores y luces (igual que draw_layer).
  let [sx, sy] = st.stretch;
  let [mbx, mby] = st.motionBlur;
  let rgb = st.rgbSplit;
  let glows: Glow[] = [];
  let clipPath: string | undefined;
  let clipPoly: LayerView["clipPoly"] = null;
  let softMask: string | undefined;
  let dip: LayerView["dip"] = null;
  const aspect = fw / fh;
  const pOut = windowProgress(v.trOut, f);
  if (pOut != null) {
    const t = transitionFrame(v.trOut!.kind, pOut, aspect);
    opacity *= t.outOpacity;
    dx += t.outOffset[0];
    dy += t.outOffset[1];
    k *= t.outScale;
    rot += t.outRotation;
    blurOut = t.outBlur;
    sx *= t.outStretch[0];
    sy *= t.outStretch[1];
    mbx = Math.hypot(mbx, t.outMotionBlur[0]);
    mby = Math.hypot(mby, t.outMotionBlur[1]);
    rgb += t.outRgbSplit;
    if (t.dip) dip = { color: t.dip[0], alpha: t.dip[1] };
  }
  const pIn = windowProgress(v.trIn, f);
  if (pIn != null) {
    const t = transitionFrame(v.trIn!.kind, pIn, aspect);
    opacity *= t.inOpacity;
    dx += t.inOffset[0];
    dy += t.inOffset[1];
    k *= t.inScale;
    rot += t.inRotation;
    blurIn = t.inBlur;
    sx *= t.inStretch[0];
    sy *= t.inStretch[1];
    mbx = Math.hypot(mbx, t.inMotionBlur[0]);
    mby = Math.hypot(mby, t.inMotionBlur[1]);
    rgb += t.inRgbSplit;
    glows = t.glows;
    const [x0, y0, x1, y1] = t.inRect;
    if (x0 !== 0 || y0 !== 0 || x1 !== 1 || y1 !== 1) clipPath = `inset(${y0 * 100}% ${(1 - x1) * 100}% ${(1 - y1) * 100}% ${x0 * 100}%)`;
    if (t.inIris != null) clipPath = `circle(${(t.inIris * Math.hypot(fw, fh)) / 2}px at 50% 50%)`;
    if (t.inPolys) {
      clipPoly = { id: `tp-${clip.id}`, d: polygonsPath(t.inPolys) };
      // Si ya hay un rectángulo o un círculo, el polígono se aplica en su lugar (no coinciden en ninguna transición).
      clipPath = `url(#${clipPoly.id})`;
    }
    if (t.flash) dip = { color: t.flash[0], alpha: t.flash[1] };
    // Borde suave: máscara de degradado sobre el cuadro (como `SoftEdge::alpha`).
    if (t.inSoft) softMask = softMaskCss(t.inSoft);
  }
  const s = tr.scale * k;
  const color = look.color;
  // Desenfoque estático (antes del color, como al decodificar) y el de transiciones,
  // animaciones y movimiento (después del color y las ruedas, como `finish` en draw_layer).
  const trBlur = Math.hypot(blurOut, blurIn, st.blur);
  const staticBlur = color.blur * fh;
  const blur: [number, number] = [Math.hypot(trBlur, mbx) * fh, Math.hypot(trBlur, mby) * fh];
  // Separación de colores en píxeles del cuadro, antes de escalar (como en la exportación).
  const rgbPx = Math.round(rgb * fw);
  // Ruedas: una tabla por canal con los mismos 256 valores que la exportación (el
  // navegador trunca al pasar a 8 bits; el +¼ hace que el truncado dé el redondeo).
  const wheels = wheelsNeutral(color.wheels)
    ? null
    : ([0, 1, 2] as const).map((c) => Array.from({ length: 256 }, (_, i) => ((Math.round(wheelApply(wheelsOf(color), c, i / 255) * 255) + 0.25) / 255).toFixed(5)).join(" "));
  const needsFilter = hasColor(color) || !!wheels || staticBlur > 0 || blur[0] > 0 || blur[1] > 0 || rgbPx !== 0;
  const fid = `lk-${clip.id}`;
  return {
    slot,
    look,
    tf: tr,
    clipPath,
    clipPoly,
    softMask,
    box: { left: fw / 2 - base[0] / 2, top: fh / 2 - base[1] / 2, width: base[0], height: base[1] },
    center: [fw / 2 + (tr.x + dx) * fw, fh / 2 + (tr.y + dy) * fh],
    scale: s,
    transform: `translate(${(tr.x + dx) * fw}px, ${(tr.y + dy) * fh}px) rotate(${tr.rotation + rot}deg) scale(${s * sx * (tr.flipH ? -1 : 1)}, ${s * sy * (tr.flipV ? -1 : 1)})`,
    opacity: Math.max(0, Math.min(1, opacity)),
    z: v.trackZ * 1000 + v.order * 2,
    filter: needsFilter ? `url(#${fid})` : undefined,
    // (Volteado, la exportación desplaza el rojo sobre la imagen ya volteada; aquí el
    // filtro va antes del volteo, así que el desplazamiento cambia de sentido.)
    filterDef: needsFilter ? { id: fid, matrix: hasColor(color) ? matrixValues(colorMatrix(color)) : null, wheels, staticBlur, blur, rgb: tr.flipH ? -rgbPx : rgbPx } : null,
    stretch: [sx, sy],
    drawnRotation: tr.rotation + rot,
    glows: glows.filter((g) => g.alpha > 0).map((g) => glowCss(g, fw, fh)),
    vignette: color.vignette,
    dip,
    textUrl,
    revealPoly,
    maskUrl: maskImage(look.mask, base[0] / base[1]),
    crop: cropClip(look.crop),
    blend: look.blend === "normal" ? undefined : (BLEND_CSS[look.blend] as LayerView["blend"]),
    gl: glLook(slot, look),
  };
}

/** Clave de color y LUT del clip (solo en los de un medio, como en la exportación). */
function glLook(slot: Slot, look: Look): GlLook | null {
  if (slot.kind !== "video" && slot.kind !== "image") return null;
  const chroma = look.chroma ? chromaParams(look.chroma) : null;
  const table = look.lut && look.lut.intensity > 0 ? lutFor(look.lut.id) : null;
  const lut = table ? { table, intensity: look.lut!.intensity } : null;
  return chroma || lut ? { chroma, lut } : null;
}

const layers = computed<LayerView[]>(() => {
  const fr = frame.value;
  if (!fr) return [];
  const f = tl.playhead;
  return visibleLayers.value.map((s) => layerView(s, f, fr.width, fr.height)).filter((l): l is LayerView => !!l);
});
const layerById = computed(() => new Map(layers.value.map((l) => [l.slot.clip.id, l])));

function layerStyle(id: Uuid) {
  const l = layerById.value.get(id);
  if (!l) return {};
  const mask = l.maskUrl ? { maskImage: `url(${l.maskUrl})`, WebkitMaskImage: `url(${l.maskUrl})`, maskSize: "100% 100%", WebkitMaskSize: "100% 100%" } : {};
  return { left: `${l.box.left}px`, top: `${l.box.top}px`, width: `${l.box.width}px`, height: `${l.box.height}px`, transform: l.transform, opacity: l.opacity, ...mask };
}

// --- Sincronización ---

function expectedTime(clip: Clip, f: number, center: boolean): number {
  return Math.max(0, sourceSecondsAt(clip, center ? f + 0.5 : f, tl.rate));
}

function applyAudio(el: HTMLMediaElement, slot: Slot, f: number) {
  const silent = !slot.audible || playback.muted;
  const volume = evalKeys(lookOf(slot.clip.look).keyframes.volume, f - slot.clip.start) ?? slot.clip.volume;
  setElementEq(el, eqFilters(slot.clip.eq));
  setElementVoice(el, slot.clip.voice ?? "none");
  setElementGain(el, silent ? 0 : volume * slot.trackGain * audioFadeGain(slot.clip, f, slot.audio?.xIn ?? null, slot.audio?.xOut ?? null) * playback.volume);
}

function sync(f: number, playing: boolean) {
  for (const slot of slots.value) {
    const el = elements.get(slot.clip.id);
    if (!el || !slot.src) continue;
    applyAudio(el, slot, f);
    // Con curva de velocidad, la del instante (el navegador admite de 1/16 a 16; fuera
    // de eso se recoloca al desviarse) y el tono cambia con ella, como al exportar.
    const curved = !!slot.clip.speedCurve && !slot.clip.freeze;
    const rate = Math.min(16, Math.max(0.0625, (curved ? speedAt(slot.clip, f + 0.5 - slot.clip.start) : slot.clip.speed) * tl.playRate));
    if (el.preservesPitch !== !curved) el.preservesPitch = !curved;
    if (Math.abs(el.playbackRate - rate) > 0.001) el.playbackRate = rate;
    const from = slot.visual?.from ?? slot.audio?.from ?? slot.clip.start;
    const to = slot.visual?.to ?? slot.audio?.to ?? clipEnd(slot.clip);
    const covers = f >= from && f < to;
    if (covers) {
      let want = expectedTime(slot.clip, f, !playing);
      // Pasado el final del medio (segunda mitad de una transición): se queda en el
      // último fotograma. Un elemento terminado volvería al principio con play().
      const end = Number.isFinite(el.duration) && el.duration > 0 ? el.duration - 0.25 / tl.fps : Infinity;
      const pastEnd = want >= end;
      if (pastEnd) want = end;
      // Antes del principio del medio (transición): se queda en el primer fotograma.
      const holding = !!slot.clip.freeze || pastEnd || el.ended || sourceSecondsAt(slot.clip, f, tl.rate) < 0;
      if (playing && !holding) {
        if (el.paused) {
          if (Math.abs(el.currentTime - want) > 0.04) el.currentTime = want;
          void el.play().catch(() => {});
        } else if (Math.abs(el.currentTime - want) > 0.15 * rate) {
          el.currentTime = want;
        }
      } else {
        if (!el.paused) el.pause();
        if (Math.abs(el.currentTime - want) > 0.5 / tl.fps) el.currentTime = want;
      }
    } else {
      // Precargado: en pausa y en su punto de entrada.
      if (!el.paused) el.pause();
      const start = expectedTime(slot.clip, from, false);
      if (Math.abs(el.currentTime - start) > 0.05) el.currentTime = start;
    }
  }
}

let raf = 0;
let startTime = 0;
let startFrame = 0;
/** Último fotograma que escribió el reloj: si el cabezal es otro, alguien buscó. */
let written = 0;

function tick(now: number) {
  if (tl.playhead !== written) {
    // Búsqueda durante la reproducción (regla, Inicio, marcadores…): el reloj sigue desde ahí.
    startFrame = tl.playhead;
    startTime = now;
  }
  const f = startFrame + ((now - startTime) / 1000) * tl.fps * tl.playRate;
  const end = tl.outPoint != null && startFrame < tl.outPoint ? tl.outPoint : tl.duration;
  if (f >= end) {
    tl.seek(end);
    tl.playing = false;
    return;
  }
  const whole = Math.floor(f);
  if (whole !== tl.playhead) tl.playhead = whole;
  written = tl.playhead;
  sync(f, true);
  raf = requestAnimationFrame(tick);
}

function start() {
  if (tl.duration <= 0) {
    tl.playing = false;
    return;
  }
  resumeAudio();
  if (tl.playhead >= tl.duration - 1) tl.seek(tl.inPoint ?? 0);
  startFrame = tl.playhead;
  startTime = performance.now();
  written = tl.playhead;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(tick);
}

function stop() {
  cancelAnimationFrame(raf);
  for (const el of elements.values()) if (!el.paused) el.pause();
  sync(tl.playhead, false);
}

watch(
  () => tl.playing,
  (p) => (p ? start() : stop()),
);

// En pausa, cualquier cambio de posición o de la línea de tiempo se refleja al instante.
watch(
  () => [tl.playhead, tl.timeline, playback.volume, playback.muted] as const,
  () => {
    if (!tl.playing) requestAnimationFrame(() => sync(tl.playhead, false));
  },
);

// Si cambia la velocidad durante la reproducción, el reloj continúa desde aquí.
watch(
  () => tl.playRate,
  () => {
    if (tl.playing) {
      startFrame = tl.playhead;
      startTime = performance.now();
    }
  },
);

function onLoaded() {
  requestAnimationFrame(() => sync(tl.playhead, tl.playing));
}

function onError(slot: Slot, e: Event) {
  const el = e.target as HTMLMediaElement;
  logError(`Programa: «${media.value.get(slot.mediaId)?.name}» (${slot.proxy ? "proxy" : "original"}): ${mediaErrorReason(el)}`);
  if (!slot.proxy) {
    playback.nativeFailed.add(slot.mediaId);
    const rt = project.runtime[slot.mediaId];
    if (!rt?.proxy && !jobs.forMedia(slot.mediaId, "proxy")) void flows.generateProxy(slot.mediaId);
  }
}

let observer: ResizeObserver | undefined;
onMounted(() => {
  observer = new ResizeObserver(([entry]) => {
    if (entry) stageSize.value = { w: entry.contentRect.width, h: entry.contentRect.height };
  });
  if (stage.value) observer.observe(stage.value);
  requestAnimationFrame(() => sync(tl.playhead, false));
});

onBeforeUnmount(() => {
  observer?.disconnect();
  tl.playing = false;
  cancelAnimationFrame(raf);
});

/** Recorte como `clip-path` (en el propio clip; se voltea y gira con él, como en la exportación). */
function cropClip(c: { left: number; top: number; right: number; bottom: number }): string | undefined {
  if (!c.left && !c.top && !c.right && !c.bottom) return undefined;
  return `inset(${c.top * 100}% ${c.right * 100}% ${c.bottom * 100}% ${c.left * 100}%)`;
}

const vignetteBg = (v: number) => `radial-gradient(ellipse farthest-corner at center, rgba(0,0,0,0) 50%, rgba(0,0,0,${v}) 100%)`;
const isEmpty = computed(() => tl.timeline.tracks.every((t) => !t.clips.length));
</script>

<template>
  <div ref="stage" class="program">
    <div
      v-if="frame"
      class="frame"
      :style="{ left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` }"
    >
      <svg class="defs" width="0" height="0" aria-hidden="true">
        <defs>
          <filter
            v-for="l in layers.filter((x) => x.filterDef)"
            :id="l.filterDef!.id"
            :key="l.filterDef!.id"
            color-interpolation-filters="sRGB"
            x="0"
            y="0"
            width="100%"
            height="100%"
          >
            <feGaussianBlur v-if="l.filterDef!.staticBlur > 0" :stdDeviation="l.filterDef!.staticBlur" />
            <feColorMatrix v-if="l.filterDef!.matrix" type="matrix" :values="l.filterDef!.matrix" />
            <!-- Ruedas de color: tabla por canal (como Grade::apply). -->
            <feComponentTransfer v-if="l.filterDef!.wheels">
              <feFuncR type="table" :tableValues="l.filterDef!.wheels[0]" />
              <feFuncG type="table" :tableValues="l.filterDef!.wheels[1]" />
              <feFuncB type="table" :tableValues="l.filterDef!.wheels[2]" />
            </feComponentTransfer>
            <feGaussianBlur v-if="l.filterDef!.blur[0] > 0 || l.filterDef!.blur[1] > 0" :stdDeviation="`${l.filterDef!.blur[0]} ${l.filterDef!.blur[1]}`" />
            <template v-if="l.filterDef!.rgb">
              <!-- Separación de colores: rojo a la izquierda, azul a la derecha, sumados (como rgb_split). -->
              <feColorMatrix type="saturate" values="1" result="base" />
              <feColorMatrix in="base" type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" result="sr" />
              <feOffset in="sr" :dx="-l.filterDef!.rgb" dy="0" result="r" />
              <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" result="g" />
              <feColorMatrix in="base" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" result="sb" />
              <feOffset in="sb" :dx="l.filterDef!.rgb" dy="0" result="b" />
              <!-- k1 = −1: los colores se suman (no se solapan) y la opacidad es la unión. -->
              <feComposite in="r" in2="g" operator="arithmetic" k1="-1" k2="1" k3="1" k4="0" result="rg" />
              <feComposite in="rg" in2="b" operator="arithmetic" k1="-1" k2="1" k3="1" k4="0" />
            </template>
          </filter>
          <clipPath v-for="l in layers.filter((x) => x.clipPoly)" :id="l.clipPoly!.id" :key="l.clipPoly!.id" clipPathUnits="objectBoundingBox">
            <path :d="l.clipPoly!.d" />
          </clipPath>
          <clipPath v-for="l in layers.filter((x) => x.revealPoly)" :id="l.revealPoly!.id" :key="l.revealPoly!.id" clipPathUnits="objectBoundingBox">
            <path :d="l.revealPoly!.d" />
          </clipPath>
        </defs>
      </svg>

      <template v-for="s in slots" :key="s.clip.id">
        <div
          v-if="s.kind !== 'audio'"
          class="clipbox"
          :class="{ shown: layerById.has(s.clip.id) }"
          :data-clip="s.clip.id"
          :style="{
            zIndex: layerById.get(s.clip.id)?.z ?? 0,
            clipPath: layerById.get(s.clip.id)?.clipPath,
            mixBlendMode: layerById.get(s.clip.id)?.blend,
            maskImage: layerById.get(s.clip.id)?.softMask,
            WebkitMaskImage: layerById.get(s.clip.id)?.softMask,
          }"
        >
          <div class="layer" :style="layerStyle(s.clip.id)">
            <div class="cropbox" :style="{ clipPath: layerById.get(s.clip.id)?.crop }">
            <PooledMedia
              v-if="s.kind === 'video' && s.src"
              kind="video"
              :src="s.src"
              :filter="layerById.get(s.clip.id)?.filter"
              :gl="layerById.get(s.clip.id)?.gl"
              :bind-el="(el) => bind(s.clip.id, el)"
              @loadedmetadata="onLoaded"
              @error="onError(s, $event)"
            />
            <KeyedImage
              v-else-if="s.kind === 'image' && s.src && layerById.get(s.clip.id)?.gl"
              :src="s.src"
              :look="layerById.get(s.clip.id)!.gl!"
              :filter="layerById.get(s.clip.id)?.filter"
            />
            <img
              v-else-if="s.kind === 'image' && s.src"
              :src="s.src"
              alt=""
              draggable="false"
              class="fill"
              :style="{ filter: layerById.get(s.clip.id)?.filter }"
            />
            <div
              v-else-if="s.kind === 'fill'"
              class="fill bgfill"
              :style="{ background: fillCss(fillOf(s.clip)!), filter: layerById.get(s.clip.id)?.filter }"
            />
            <img
              v-else-if="s.kind === 'text' && layerById.get(s.clip.id)?.textUrl"
              :src="layerById.get(s.clip.id)!.textUrl!"
              alt=""
              draggable="false"
              class="fill"
              :style="{
                filter: layerById.get(s.clip.id)?.filter,
                clipPath: layerById.get(s.clip.id)?.revealPoly ? `url(#${layerById.get(s.clip.id)!.revealPoly!.id})` : undefined,
              }"
            />
            <div v-if="(layerById.get(s.clip.id)?.vignette ?? 0) > 0" class="fill vig" :style="{ background: vignetteBg(layerById.get(s.clip.id)!.vignette) }" />
            </div>
          </div>
        </div>
        <div
          v-if="layerById.get(s.clip.id)?.dip"
          class="dip"
          :style="{
            zIndex: layerById.get(s.clip.id)!.z + 1,
            background: layerById.get(s.clip.id)!.dip!.color ? '#fff' : '#000',
            opacity: layerById.get(s.clip.id)!.dip!.alpha,
          }"
        />
        <div
          v-for="(g, gi) in layerById.get(s.clip.id)?.glows ?? []"
          :key="`glow-${gi}`"
          class="glow"
          :style="{ zIndex: layerById.get(s.clip.id)!.z + 1, background: g, mixBlendMode: 'screen' }"
        />
        <PooledMedia
          v-if="s.kind === 'audio' && s.src"
          kind="audio"
          :src="s.src"
          :bind-el="(el) => bind(s.clip.id, el)"
          @loadedmetadata="onLoaded"
          @error="onError(s, $event)"
        />
      </template>

      <TransformOverlay :frame="{ width: frame.width, height: frame.height }" :layers="layers" />

      <div v-if="missingLayer" class="notice bad">
        <Unlink :size="18" />
        <span>{{ missingLayer.offline ? "Medio ausente" : "Este formato necesita un proxy" }}: {{ media.get(missingLayer.mediaId)?.name }}</span>
      </div>
      <div v-else-if="preparingLayer" class="notice">
        <span>Preparando la previsualización de {{ media.get(preparingLayer.mediaId)?.name }}…</span>
      </div>
      <div v-if="isEmpty" class="empty-frame">
        <span>La línea de tiempo está vacía</span>
      </div>

      <div v-if="safeAreas" class="safe" aria-hidden="true">
        <div class="action" />
        <div class="title-safe" />
        <div class="cross" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.program {
  position: absolute;
  inset: 0;
  overflow: hidden;
  /* Las capas usan z-index altos: que no se salgan del monitor (p. ej. por encima de los diálogos). */
  isolation: isolate;
}

.frame {
  position: absolute;
  overflow: hidden;
  background: #000;
}

.defs {
  position: absolute;
  width: 0;
  height: 0;
}

.clipbox {
  position: absolute;
  inset: 0;
  visibility: hidden;
  pointer-events: none;
}

.clipbox.shown {
  visibility: visible;
}

.layer {
  position: absolute;
  inset: 0;
  transform-origin: 50% 50%;
}

.cropbox {
  position: absolute;
  inset: 0;
}

.fill {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: fill;
}

.dip,
.glow {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.notice {
  position: absolute;
  left: 50%;
  bottom: 12px;
  z-index: 100000;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: 90%;
  padding: 6px 12px;
  border-radius: var(--r-control);
  background: rgb(0 0 0 / 0.72);
  color: #fff;
  font-size: var(--fs-12);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.notice.bad {
  color: #ffb3b3;
}

.empty-frame {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: rgb(255 255 255 / 0.4);
  font-size: var(--fs-13);
}

.safe {
  position: absolute;
  inset: 0;
  z-index: 100001;
  pointer-events: none;
}

.safe .action,
.safe .title-safe {
  position: absolute;
  border: 1px dashed rgb(255 255 255 / 0.45);
}

.safe .action {
  inset: 3.5%;
}

.safe .title-safe {
  inset: 5%;
  border-style: solid;
  border-color: rgb(255 255 255 / 0.3);
}

.safe .cross {
  position: absolute;
  left: 50%;
  top: 50%;
  width: 24px;
  height: 24px;
  margin: -12px 0 0 -12px;
  background:
    linear-gradient(rgb(255 255 255 / 0.5), rgb(255 255 255 / 0.5)) center / 1px 100% no-repeat,
    linear-gradient(rgb(255 255 255 / 0.5), rgb(255 255 255 / 0.5)) center / 100% 1px no-repeat;
}
</style>
