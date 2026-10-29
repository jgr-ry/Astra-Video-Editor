<script setup lang="ts">
import { computed, ref } from "vue";
import { Plus, Search, Star, X } from "@lucide/vue";
import { TRANSITION_GROUPS, TRANSITIONS } from "@/lib/look";
import { clipEnd, findClip, mediaIdOf } from "@/lib/timeline";
import { matches } from "@/lib/search";
import { fileUrl } from "@/lib/api";
import type { Clip, TransitionKind } from "@/lib/types";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import { useApp } from "@/stores/app";
import { useNotices } from "@/stores/notices";
import { startDrag } from "@/components/library/useMediaDrag";
import TransitionThumb from "./TransitionThumb.vue";
import PreviewHero from "./PreviewHero.vue";

const tl = useTimeline();
const project = useProject();
const app = useApp();
const query = ref("");

const favId = (k: TransitionKind) => `transition:${k}`;
const filtered = computed(() => TRANSITIONS.filter((t) => matches(query.value, t.label, t.group)));
const sections = computed(() => {
  const favs = filtered.value.filter((t) => app.isFavorite(favId(t.kind)));
  const out = favs.length ? [{ title: "Favoritas", items: favs }] : [];
  for (const g of TRANSITION_GROUPS) {
    const items = filtered.value.filter((t) => t.group === g);
    if (items.length) out.push({ title: g, items });
  }
  return out;
});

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

// --- Vista previa grande ---
/** Transición seleccionada en la línea de tiempo (su tipo y sus dos clips). */
const selected = computed(() => {
  for (const t of tl.timeline.tracks) {
    const tr = t.transitions?.find((x) => x.id === tl.selectedTransition);
    if (tr) return tr;
  }
  return null;
});
const hovered = ref<TransitionKind | null>(null);
const shown = computed<TransitionKind>(() => hovered.value ?? selected.value?.kind ?? "dissolve");
const shownInfo = computed(() => TRANSITIONS.find((t) => t.kind === shown.value)!);

function thumbOf(c: Clip | undefined): string | null {
  if (!c) return null;
  const t = project.runtime[mediaIdOf(c)]?.thumbnail;
  return t ? fileUrl(t) : null;
}
/** Imágenes de los clips del corte (el de la transición seleccionada o el más cercano). */
const images = computed(() => {
  const pair = selected.value ? { left: selected.value.left, right: selected.value.right } : nearestCut();
  if (!pair) return { a: null, b: null };
  return { a: thumbOf(findClip(tl.timeline, pair.left)?.clip), b: thumbOf(findClip(tl.timeline, pair.right)?.clip) };
});
const fromClips = computed(() => !!images.value.a && !!images.value.b);
</script>

<template>
  <div class="transitions">
    <PreviewHero :title="shownInfo.label" :meta="`${shownInfo.group} · 1 s`" :source="fromClips ? 'clips' : 'sample'">
      <TransitionThumb :kind="shown" :autoplay="!app.settings.reduceMotion" :a="fromClips ? images.a : null" :b="fromClips ? images.b : null" />
    </PreviewHero>
    <label class="search">
      <Search :size="14" class="faint" />
      <input v-model="query" type="search" placeholder="Buscar transiciones" aria-label="Buscar transiciones" />
      <button v-if="query" type="button" class="clear" aria-label="Borrar la búsqueda" @click="query = ''"><X :size="13" /></button>
    </label>
    <p v-if="!sections.length" class="empty faint">Ninguna transición coincide con «{{ query }}».</p>
    <p v-else-if="!query" class="intro faint">Arrastra una transición al corte entre dos clips. Con <kbd>+</kbd> se aplica al corte más cercano al cabezal.</p>
    <section v-for="sct in sections" :key="sct.title" class="group">
      <h3>{{ sct.title }}</h3>
      <div class="grid">
        <div
          v-for="t in sct.items"
          :key="t.kind"
          class="card"
          :class="{ shown: shown === t.kind }"
          role="button"
          tabindex="0"
          :aria-label="`Transición: ${t.label}`"
          @pointerenter="hovered = t.kind"
          @focus="hovered = t.kind"
          @pointerdown="!($event.target as HTMLElement).closest('button') && startDrag($event, { type: 'transition', kind: t.kind }, t.label)"
          @dblclick="apply(t.kind)"
          @keydown.enter="apply(t.kind)"
        >
          <span class="wrap">
            <TransitionThumb :kind="t.kind" />
            <button
              type="button"
              class="fav"
              :class="{ on: app.isFavorite(favId(t.kind)) }"
              :aria-pressed="app.isFavorite(favId(t.kind))"
              :aria-label="app.isFavorite(favId(t.kind)) ? `Quitar ${t.label} de favoritas` : `Añadir ${t.label} a favoritas`"
              @click.stop="app.toggleFavorite(favId(t.kind))"
            >
              <Star :size="12" :stroke-width="2.2" />
            </button>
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

.search {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  margin: 2px 0 6px;
  padding: 0 8px;
  border: 1px solid var(--line-strong);
  border-radius: var(--r-control);
  background: var(--stage);
}

.search:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font-size: var(--fs-12);
}

.search input::-webkit-search-cancel-button {
  display: none;
}

.clear {
  display: grid;
  place-items: center;
  padding: 2px;
  border: 0;
  background: none;
  color: var(--text-3);
  cursor: pointer;
}

.intro,
.empty {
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
  gap: 12px 10px;
}

.card {
  display: grid;
  gap: 6px;
  outline: none;
  cursor: grab;
}

.wrap {
  position: relative;
  display: block;
  border-radius: 7px;
  transition:
    transform var(--dur-fast),
    box-shadow var(--dur-fast);
}

.card:hover .wrap,
.card:focus-visible .wrap {
  transform: translateY(-1px);
  box-shadow:
    0 0 0 2px var(--accent),
    0 6px 16px rgb(0 0 0 / 0.4);
}

.card.shown:not(:hover) .wrap {
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 70%, transparent);
}

.add,
.fav {
  position: absolute;
  top: 5px;
  display: grid;
  place-items: center;
  padding: 0;
  border: 0;
  border-radius: 6px;
  opacity: 0;
  transition: opacity var(--dur-fast);
  z-index: 5;
  cursor: pointer;
}

.add {
  right: 5px;
  width: 24px;
  height: 24px;
  background: var(--accent);
  color: var(--on-accent);
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.45);
}

.fav {
  left: 5px;
  width: 22px;
  height: 22px;
  background: rgb(0 0 0 / 0.5);
  color: #fff;
  backdrop-filter: blur(4px);
}

.fav.on {
  opacity: 1;
  color: #ffc94d;
}

.fav.on :deep(svg) {
  fill: currentColor;
}

.card:hover .add,
.card:hover .fav,
.add:focus-visible,
.fav:focus-visible {
  opacity: 1;
}

.name {
  display: -webkit-box;
  overflow: hidden;
  font-size: var(--fs-12);
  line-height: 1.3;
  color: var(--text-2);
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.card:hover .name,
.card.shown .name {
  color: var(--text);
}

@media (prefers-reduced-motion: reduce) {
  .wrap {
    transition: none;
  }
}
</style>
