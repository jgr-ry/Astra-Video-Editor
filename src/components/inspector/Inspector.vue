<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useProject } from "@/stores/project";
import { useTimeline } from "@/stores/timeline";
import { formatBytes } from "@/lib/format";
import { formatDuration } from "@/lib/timecode";
import MediaInspector from "./MediaInspector.vue";
import ProjectInspector from "./ProjectInspector.vue";
import ClipInspector from "./ClipInspector.vue";
import TransitionInspector from "./TransitionInspector.vue";
import PropList from "./PropList.vue";

const project = useProject();
const tl = useTimeline();
const sel = computed(() => project.selectedMedia);

/** Muestra lo último que se ha seleccionado: medios de la biblioteca o clips. */
const target = ref<"media" | "clips">("media");
watch(
  () => tl.selection,
  (s) => {
    if (s.length) target.value = "clips";
    else if (target.value === "clips") target.value = "media";
  },
);
watch(
  () => project.selection,
  (s) => {
    if (s.length) target.value = "media";
  },
);
const clips = computed(() => (target.value === "clips" ? tl.selectedClips : []));

const summary = computed(() => {
  const list = sel.value;
  const count = (k: string) => list.filter((m) => m.kind === k).length;
  return [
    { label: "Vídeos", value: String(count("video")) },
    { label: "Audios", value: String(count("audio")) },
    { label: "Imágenes", value: String(count("image")) },
    { label: "Duración total", value: formatDuration(list.reduce((s, m) => s + (m.info.duration ?? 0), 0)) },
    { label: "Tamaño total", value: formatBytes(list.reduce((s, m) => s + m.fingerprint.size, 0)) },
  ];
});

const allFav = computed(() => sel.value.every((m) => m.favorite));
</script>

<template>
  <aside class="inspector" aria-label="Inspector">
    <header class="head">
      <h2 v-if="tl.selectedTransition">Transición</h2>
      <h2 v-else-if="clips.length">{{ clips.length === 1 ? "Clip" : `${clips.length} clips seleccionados` }}</h2>
      <h2 v-else>{{ sel.length === 0 ? "Proyecto" : sel.length === 1 ? "Medio" : `${sel.length} medios seleccionados` }}</h2>
    </header>
    <div class="scroll">
      <TransitionInspector v-if="tl.selectedTransition" />
      <ClipInspector v-else-if="clips.length" :items="clips" />
      <MediaInspector v-else-if="sel.length === 1" :key="sel[0]!.id" :item="sel[0]!" />
      <div v-else-if="sel.length > 1">
        <PropList title="Selección" :rows="summary" />
        <div class="multi-actions">
          <button type="button" class="btn small" @click="project.setFavorite(sel.map((m) => m.id), !allFav)">
            {{ allFav ? "Quitar de favoritos" : "Añadir a favoritos" }}
          </button>
          <button type="button" class="btn small" @click="project.removeMedia(sel.map((m) => m.id))">Quitar del proyecto</button>
        </div>
      </div>
      <ProjectInspector v-else />
    </div>
  </aside>
</template>

<style scoped>
.inspector {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
}

.head {
  display: flex;
  align-items: center;
  height: 44px;
  padding: 0 14px;
  border-bottom: 1px solid var(--line);
}

h2 {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}

.scroll {
  overflow-y: auto;
  padding-bottom: 16px;
}

.multi-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  padding: 4px 14px;
}
</style>
