<script setup lang="ts">
import { computed } from "vue";
import { Plus } from "@lucide/vue";
import { TRANSITION_GROUPS, TRANSITIONS } from "@/lib/look";
import { clipEnd } from "@/lib/timeline";
import type { TransitionKind } from "@/lib/types";
import { useTimeline } from "@/stores/timeline";
import { useNotices } from "@/stores/notices";
import { startDrag } from "@/components/library/useMediaDrag";
import TransitionThumb from "./TransitionThumb.vue";

const tl = useTimeline();
const groups = computed(() => TRANSITION_GROUPS.filter((g) => TRANSITIONS.some((t) => t.group === g)));

/** Corte más cercano al cabezal (en la pista del clip seleccionado, o en cualquiera de vídeo). */
function nearestCut() {
  const selTrack = tl.selectedClips.find((x) => x.track.kind === "video")?.track;
  const tracks = selTrack ? [selTrack] : tl.timeline.tracks.filter((t) => t.kind === "video" && !t.locked);
  let best: { left: string; right: string; at: number; d: number } | null = null;
  for (const t of tracks) {
    for (let i = 0; i + 1 < t.clips.length; i++) {
      const a = t.clips[i]!;
      const b = t.clips[i + 1]!;
      if (clipEnd(a) !== b.start) continue;
      const d = Math.abs(b.start - tl.playhead);
      if (!best || d < best.d) best = { left: a.id, right: b.id, at: b.start, d };
    }
  }
  return best;
}

async function apply(kind: TransitionKind) {
  const cut = nearestCut();
  if (!cut) {
    useNotices().push({ level: "info", title: "No hay ningún corte", detail: "Coloca dos clips seguidos en la misma pista y arrastra la transición entre ellos." });
    return;
  }
  tl.monitor = "program";
  const frames = Math.round(tl.fps);
  await tl.edit({ op: "addTransition", leftClipId: cut.left, rightClipId: cut.right, kind, frames }, { select: false });
  tl.seek(cut.at - Math.floor(frames / 2));
}
</script>

<template>
  <div class="transitions">
    <p class="intro faint">Arrastra una transición al corte entre dos clips. Con <kbd>+</kbd> se aplica al corte más cercano al cabezal.</p>
    <section v-for="g in groups" :key="g" class="group">
      <h3>{{ g }}</h3>
      <div class="grid">
        <div
          v-for="t in TRANSITIONS.filter((x) => x.group === g)"
          :key="t.kind"
          class="card"
          role="button"
          tabindex="0"
          :aria-label="`Transición: ${t.label}`"
          @pointerdown="!($event.target as HTMLElement).closest('button.add') && startDrag($event, { type: 'transition', kind: t.kind }, t.label)"
          @dblclick="apply(t.kind)"
          @keydown.enter="apply(t.kind)"
        >
          <span class="wrap">
            <TransitionThumb :kind="t.kind" />
            <button type="button" class="add" title="Aplicar al corte más cercano" aria-label="Aplicar al corte más cercano" @click.stop="apply(t.kind)"><Plus :size="14" :stroke-width="2.5" /></button>
          </span>
          <span class="name">{{ t.label }}</span>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.transitions {
  overflow-y: auto;
  padding: 12px;
}

.intro {
  margin-bottom: 4px;
  font-size: var(--fs-12);
  line-height: 1.45;
}

.group {
  display: grid;
  gap: 8px;
  padding: 10px 0;
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
  gap: 10px;
}

.card {
  display: grid;
  gap: 5px;
  outline: none;
  cursor: grab;
}

.wrap {
  position: relative;
  display: block;
}

.card:hover :deep(.thumb),
.card:focus-visible :deep(.thumb) {
  box-shadow: 0 0 0 2px var(--accent);
}

.add {
  position: absolute;
  top: 5px;
  right: 5px;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: var(--accent);
  color: var(--on-accent);
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.45);
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.card:hover .add,
.add:focus-visible {
  opacity: 1;
}

.name {
  font-size: var(--fs-12);
  color: var(--text-2);
}
</style>
