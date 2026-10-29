<script setup lang="ts">
import { ref } from "vue";
import { ChevronDown, ChevronUp } from "@lucide/vue";

// Vista previa grande de lo que está bajo el ratón (o lo último que se señaló) en los
// paneles de transiciones y efectos. Se puede plegar; se recuerda en este equipo.

defineProps<{ title: string; meta?: string; source: "clips" | "sample" }>();

const KEY = "astra.previewHero.open";
function load(): boolean {
  try {
    return localStorage.getItem(KEY) !== "0";
  } catch {
    return true;
  }
}
const open = ref(load());
function toggle() {
  open.value = !open.value;
  try {
    localStorage.setItem(KEY, open.value ? "1" : "0");
  } catch {
    /* sin almacenamiento: solo dura esta sesión */
  }
}
</script>

<template>
  <section class="hero" :class="{ closed: !open }" aria-label="Vista previa">
    <div v-if="open" class="stage"><slot /></div>
    <header class="bar">
      <div class="text">
        <span class="title">{{ title }}</span>
        <span v-if="meta" class="meta faint">{{ meta }}</span>
      </div>
      <span class="chip" :title="source === 'clips' ? 'Se ve con las imágenes de tus clips' : 'Selecciona clips para verla con tus imágenes'">
        {{ source === "clips" ? "Con tus clips" : "Ejemplo" }}
      </span>
      <button type="button" class="icon-btn" :aria-label="open ? 'Plegar la vista previa' : 'Desplegar la vista previa'" :title="open ? 'Plegar' : 'Desplegar'" @click="toggle">
        <ChevronUp v-if="open" :size="14" />
        <ChevronDown v-else :size="14" />
      </button>
    </header>
  </section>
</template>

<style scoped>
.hero {
  position: sticky;
  top: -12px;
  z-index: 2;
  display: grid;
  gap: 8px;
  margin: -12px -12px 4px;
  padding: 12px 12px 10px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
}

.stage {
  max-width: 340px;
  width: 100%;
  margin: 0 auto;
  border-radius: 9px;
  box-shadow: 0 10px 30px rgb(0 0 0 / 0.45);
}

.stage :deep(.thumb) {
  aspect-ratio: 16 / 9;
  border-radius: 9px;
}

.bar {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.text {
  display: grid;
  min-width: 0;
  flex: 1;
}

.title {
  overflow: hidden;
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta {
  font-size: var(--fs-11);
}

.chip {
  flex: none;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--panel-2);
  color: var(--text-2);
  font-size: var(--fs-11);
}

.icon-btn {
  flex: none;
}
</style>
