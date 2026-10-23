<script setup lang="ts">
import { computed } from "vue";
import { useLayout } from "@/stores/layout";
import Splitter from "./Splitter.vue";
import MediaLibrary from "@/components/library/MediaLibrary.vue";
import PreviewMonitor from "@/components/preview/PreviewMonitor.vue";
import Inspector from "@/components/inspector/Inspector.vue";
import TimelinePanel from "@/components/timeline/TimelinePanel.vue";

const layout = useLayout();
const s = layout.sizes;

const grid = computed(() => ({
  gridTemplateColumns: `${s.library}px var(--gutter) minmax(320px, 1fr) var(--gutter) ${s.inspector}px`,
  gridTemplateRows: `minmax(240px, 1fr) var(--gutter) ${s.timeline}px`,
}));

// Tamaño al empezar cada arrastre: el divisor emite desplazamientos acumulados.
let start = 0;
const begin = (v: number) => () => (start = v);
</script>

<template>
  <div class="workspace" :style="grid">
    <MediaLibrary class="panel area-library" />
    <Splitter
      direction="col"
      label="Ancho de la biblioteca"
      class="split-a"
      @start="begin(s.library)()"
      @drag="(d) => layout.set('library', start + d)"
      @nudge="(d) => layout.set('library', s.library + d)"
      @reset="layout.resetOne('library')"
    />
    <PreviewMonitor class="panel area-stage" />
    <Splitter
      direction="col"
      label="Ancho del inspector"
      class="split-b"
      @start="begin(s.inspector)()"
      @drag="(d) => layout.set('inspector', start - d)"
      @nudge="(d) => layout.set('inspector', s.inspector - d)"
      @reset="layout.resetOne('inspector')"
    />
    <Inspector class="panel area-inspector" />
    <Splitter
      direction="row"
      label="Altura de la línea de tiempo"
      class="split-c"
      @start="begin(s.timeline)()"
      @drag="(d) => layout.set('timeline', start - d)"
      @nudge="(d) => layout.set('timeline', s.timeline - d)"
      @reset="layout.resetOne('timeline')"
    />
    <TimelinePanel class="panel area-timeline" />
  </div>
</template>

<style scoped>
.workspace {
  display: grid;
  height: 100%;
  padding: 0 var(--gutter) var(--gutter);
}

.panel {
  min-width: 0;
  min-height: 0;
  border-radius: var(--r-panel);
  background: var(--panel);
  overflow: hidden;
}

.area-library {
  grid-area: 1 / 1;
}

.split-a {
  grid-area: 1 / 2;
}

.area-stage {
  grid-area: 1 / 3;
}

.split-b {
  grid-area: 1 / 4;
}

.area-inspector {
  grid-area: 1 / 5;
}

.split-c {
  grid-area: 2 / 1 / 3 / 6;
}

.area-timeline {
  grid-area: 3 / 1 / 4 / 6;
}
</style>
