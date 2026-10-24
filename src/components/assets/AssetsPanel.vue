<script setup lang="ts">
import { ref } from "vue";
import { ArrowRightLeft, Film, Sparkles, Type } from "@lucide/vue";
import MediaLibrary from "@/components/library/MediaLibrary.vue";
import TitlesBrowser from "./TitlesBrowser.vue";
import TransitionsBrowser from "./TransitionsBrowser.vue";
import EffectsBrowser from "./EffectsBrowser.vue";

// Panel izquierdo: medios del proyecto y recursos creativos (títulos,
// transiciones, filtros y efectos) que se arrastran a la línea de tiempo.

type Tab = "media" | "titles" | "transitions" | "effects";
const tab = ref<Tab>("media");
const TABS: Array<{ id: Tab; label: string; icon: unknown; hint?: string }> = [
  { id: "media", label: "Medios", icon: Film },
  { id: "titles", label: "Títulos", icon: Type, hint: "Títulos y fondos de color" },
  { id: "transitions", label: "Transiciones", icon: ArrowRightLeft },
  { id: "effects", label: "Efectos", icon: Sparkles },
];
</script>

<template>
  <section class="assets">
    <nav class="tabs" role="tablist" aria-label="Recursos">
      <button
        v-for="t in TABS"
        :key="t.id"
        type="button"
        role="tab"
        class="tab"
        :aria-selected="tab === t.id"
        :class="{ on: tab === t.id }"
        :title="t.hint"
        @click="tab = t.id"
      >
        <component :is="t.icon" :size="15" />
        <span>{{ t.label }}</span>
      </button>
    </nav>
    <MediaLibrary v-show="tab === 'media'" class="asset-view" />
    <TitlesBrowser v-if="tab === 'titles'" class="asset-view" />
    <TransitionsBrowser v-if="tab === 'transitions'" class="asset-view" />
    <EffectsBrowser v-if="tab === 'effects'" class="asset-view" />
  </section>
</template>

<style scoped>
.assets {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
}

.tabs {
  display: flex;
  gap: 2px;
  padding: 6px 6px 0;
  border-bottom: 1px solid var(--line);
  overflow-x: auto;
  scrollbar-width: none;
}

.tab {
  display: inline-flex;
  flex: 1;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-width: 0;
  height: 34px;
  padding: 0 8px;
  border: 0;
  border-bottom: 2px solid transparent;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-12);
  font-weight: var(--fw-medium, 500);
  white-space: nowrap;
  cursor: pointer;
}

.tab:hover {
  color: var(--text);
}

.tab.on {
  color: var(--text);
  border-bottom-color: var(--accent);
}

.tab.on svg {
  color: var(--accent);
}

.asset-view {
  min-height: 0;
}

@container (max-width: 360px) {
  .tab span {
    display: none;
  }
}
</style>
