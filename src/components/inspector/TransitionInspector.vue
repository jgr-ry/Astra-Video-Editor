<script setup lang="ts">
import { computed } from "vue";
import { Trash2 } from "@lucide/vue";
import { TRANSITION_GROUPS, TRANSITIONS } from "@/lib/look";
import { useTimeline } from "@/stores/timeline";
import type { Clip, TimelineOp } from "@/lib/types";
import TransitionThumb from "@/components/assets/TransitionThumb.vue";
import { useProject } from "@/stores/project";
import { useApp } from "@/stores/app";
import { mediaIdOf } from "@/lib/timeline";
import { fileUrl } from "@/lib/api";
import SliderField from "./SliderField.vue";

const tl = useTimeline();

const found = computed(() => {
  for (const track of tl.timeline.tracks) {
    const tr = track.transitions?.find((x) => x.id === tl.selectedTransition);
    if (tr) {
      const left = track.clips.find((c) => c.id === tr.left);
      const right = track.clips.find((c) => c.id === tr.right);
      return { tr, left, right, audio: track.kind === "audio", max: left && right ? 2 * Math.min(left.duration, right.duration) : tr.frames };
    }
  }
  return null;
});

const groups = computed(() => TRANSITION_GROUPS.filter((g) => TRANSITIONS.some((t) => t.group === g)));
const project = useProject();
const app = useApp();
const thumbOf = (c: Clip | undefined) => {
  const t = c ? project.runtime[mediaIdOf(c)]?.thumbnail : null;
  return t ? fileUrl(t) : null;
};
/** Vista previa con las imágenes de los dos clips, a la duración elegida. */
const preview = computed(() => {
  const f = found.value;
  if (!f || f.audio) return null;
  const a = thumbOf(f.left);
  const b = thumbOf(f.right);
  return { a: a && b ? a : null, b: a && b ? b : null, label: TRANSITIONS.find((t) => t.kind === f.tr.kind)?.label ?? "" };
});

function setKind(kind: (typeof TRANSITIONS)[number]["kind"]) {
  const f = found.value;
  if (f) void tl.edit({ op: "updateTransition", transitionId: f.tr.id, kind }, { select: false });
}

/** Cortes (dos clips seguidos) de las pistas desbloqueadas del mismo tipo que la transición. */
const cuts = computed(() => {
  const f = found.value;
  if (!f) return [];
  const kind = f.audio ? "audio" : "video";
  const out: Array<{ left: Clip; right: Clip }> = [];
  for (const t of tl.timeline.tracks) {
    if (t.kind !== kind || t.locked) continue;
    const clips = [...t.clips].sort((a, b) => a.start - b.start);
    for (let i = 0; i + 1 < clips.length; i++) {
      if (clips[i]!.start + clips[i]!.duration === clips[i + 1]!.start) out.push({ left: clips[i]!, right: clips[i + 1]! });
    }
  }
  return out;
});

/** La misma transición (tipo y duración) en todos los cortes, en un paso de deshacer. */
async function applyToAll() {
  const f = found.value;
  if (!f) return;
  const ops: TimelineOp[] = cuts.value.map(({ left, right }) => ({
    op: "addTransition",
    leftClipId: left.id,
    rightClipId: right.id,
    kind: f.tr.kind,
    frames: Math.max(2, Math.min(f.tr.frames, 2 * Math.min(left.duration, right.duration))),
  }));
  const { left, right } = f.tr;
  // Una operación compuesta admite hasta 100 pasos (con más cortes, varios pasos de deshacer).
  for (let i = 0; i < ops.length; i += 100) {
    if (!(await tl.edit({ op: "batch", ops: ops.slice(i, i + 100), label: "Transición en todos los cortes" }, { select: false }))) break;
  }
  // La transición se vuelve a crear con otro id: se sigue mostrando la del mismo corte.
  for (const t of tl.timeline.tracks) {
    const again = t.transitions?.find((x) => x.left === left && x.right === right);
    if (again) tl.selectedTransition = again.id;
  }
}

function setSeconds(s: number) {
  const f = found.value;
  if (f) void tl.edit({ op: "updateTransition", transitionId: f.tr.id, frames: Math.max(2, Math.min(f.max, Math.round(s * tl.fps))) }, { select: false });
}
</script>

<template>
  <div v-if="found" class="transition-inspector">
    <section v-if="preview" class="group preview">
      <TransitionThumb :kind="found.tr.kind" :autoplay="!app.settings.reduceMotion" :a="preview.a" :b="preview.b" :seconds="found.tr.frames / tl.fps" />
      <span class="preview-name">{{ preview.label }}</span>
    </section>
    <section class="group">
      <SliderField
        label="Duración"
        :model-value="found.tr.frames / tl.fps"
        :min="2 / tl.fps"
        :max="Math.max(3 / tl.fps, Math.min(found.max, 5 * tl.fps) / tl.fps)"
        :step="0.05"
        :decimals="2"
        unit=" s"
        @commit="setSeconds"
      />
      <p v-if="found.audio" class="hint faint">
        Fundido cruzado de potencia constante, centrado en el corte: un sonido baja mientras el otro sube sin bache de volumen. Si a un clip le falta material, en esa parte hay silencio.
      </p>
      <p v-else class="hint faint">Está centrada en el corte. Si un clip no tiene material de sobra, se congela su primer o último fotograma.</p>
    </section>
    <section class="group">
      <button
        type="button"
        class="btn small"
        :disabled="cuts.length < 2"
        :title="found.audio ? 'Pone este fundido cruzado en todos los cortes de las pistas de audio' : 'Pone esta transición, con esta duración, en todos los cortes de las pistas de vídeo'"
        @click="applyToAll"
      >
        Aplicar a todos los cortes ({{ cuts.length }})
      </button>
    </section>
    <section v-for="g in found.audio ? [] : groups" :key="g" class="group">
      <h3>{{ g }}</h3>
      <div class="grid">
        <button
          v-for="t in TRANSITIONS.filter((x) => x.group === g)"
          :key="t.kind"
          type="button"
          class="kind"
          :class="{ on: found.tr.kind === t.kind }"
          :aria-pressed="found.tr.kind === t.kind"
          @click="setKind(t.kind)"
        >
          <TransitionThumb :kind="t.kind" />
          <span>{{ t.label }}</span>
        </button>
      </div>
    </section>
    <section class="group">
      <button type="button" class="btn small del" @click="tl.remove()"><Trash2 :size="14" />Quitar transición</button>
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

.group:first-child {
  border-top: 0;
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(80px, 1fr));
  gap: 8px;
}

.kind {
  display: grid;
  gap: 4px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-11);
  text-align: center;
  cursor: pointer;
}

.kind.on {
  color: var(--text);
}

.kind.on :deep(.thumb) {
  box-shadow: 0 0 0 2px var(--accent);
}

.hint {
  font-size: var(--fs-11);
  line-height: 1.4;
}

.del {
  display: inline-flex;
  align-items: center;
  justify-self: start;
  gap: 6px;
}

.del:hover {
  color: var(--danger);
}

.preview :deep(.thumb) {
  aspect-ratio: 16 / 9;
  border-radius: 9px;
  box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
}

.preview-name {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}
</style>
