<script setup lang="ts">
import { computed } from "vue";
import { Trash2 } from "@lucide/vue";
import { TRANSITIONS } from "@/lib/look";
import { useTimeline } from "@/stores/timeline";
import TransitionThumb from "@/components/assets/TransitionThumb.vue";
import SliderField from "./SliderField.vue";

const tl = useTimeline();

const found = computed(() => {
  for (const track of tl.timeline.tracks) {
    const tr = track.transitions?.find((x) => x.id === tl.selectedTransition);
    if (tr) {
      const left = track.clips.find((c) => c.id === tr.left);
      const right = track.clips.find((c) => c.id === tr.right);
      return { tr, audio: track.kind === "audio", max: left && right ? 2 * Math.min(left.duration, right.duration) : tr.frames };
    }
  }
  return null;
});

const groups = computed(() => [...new Set(TRANSITIONS.map((t) => t.group))]);

function setKind(kind: (typeof TRANSITIONS)[number]["kind"]) {
  const f = found.value;
  if (f) void tl.edit({ op: "updateTransition", transitionId: f.tr.id, kind }, { select: false });
}

function setSeconds(s: number) {
  const f = found.value;
  if (f) void tl.edit({ op: "updateTransition", transitionId: f.tr.id, frames: Math.max(2, Math.min(f.max, Math.round(s * tl.fps))) }, { select: false });
}
</script>

<template>
  <div v-if="found" class="transition-inspector">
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
</style>
