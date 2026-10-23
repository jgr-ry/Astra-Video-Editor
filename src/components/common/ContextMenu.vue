<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useUi } from "@/stores/ui";
import MenuList from "./MenuList.vue";

const ui = useUi();
const el = ref<HTMLElement | null>(null);
const pos = ref({ x: 0, y: 0 });

const state = computed(() => ui.contextMenu);

function close() {
  ui.contextMenu = null;
}

function onPointerDown(e: PointerEvent) {
  if (el.value && !el.value.contains(e.target as Node)) close();
}

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.stopPropagation();
    close();
  }
}

watch(state, async (s) => {
  if (!s) {
    window.removeEventListener("pointerdown", onPointerDown, true);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("blur", close);
    return;
  }
  pos.value = { x: s.x, y: s.y };
  await nextTick();
  // Mantiene el menú dentro de la ventana.
  const r = el.value?.getBoundingClientRect();
  if (r) {
    pos.value = {
      x: Math.min(s.x, window.innerWidth - r.width - 8),
      y: Math.min(s.y, window.innerHeight - r.height - 8),
    };
  }
  window.addEventListener("pointerdown", onPointerDown, true);
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("blur", close);
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onPointerDown, true);
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("blur", close);
});
</script>

<template>
  <div v-if="state" ref="el" class="ctx" :style="{ left: `${pos.x}px`, top: `${pos.y}px` }">
    <MenuList :items="state.items" autofocus @done="close" />
  </div>
</template>

<style scoped>
.ctx {
  position: fixed;
  z-index: 90;
}
</style>
