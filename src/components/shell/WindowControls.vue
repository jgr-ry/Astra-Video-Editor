<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";

// Botones de ventana al estilo de Windows 11 (la ventana no usa el marco del sistema).
const win = getCurrentWindow();
const maximized = ref(false);
let unlisten: (() => void) | undefined;

async function sync() {
  maximized.value = await win.isMaximized();
}

onMounted(async () => {
  await sync();
  unlisten = await win.onResized(sync);
});
onBeforeUnmount(() => unlisten?.());
</script>

<template>
  <div class="controls">
    <button type="button" class="wc" aria-label="Minimizar" title="Minimizar" @click="win.minimize()">
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5h10" /></svg>
    </button>
    <button
      type="button"
      class="wc"
      :aria-label="maximized ? 'Restaurar' : 'Maximizar'"
      :title="maximized ? 'Restaurar' : 'Maximizar'"
      @click="win.toggleMaximize()"
    >
      <svg v-if="!maximized" viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="0.5" width="9" height="9" rx="1" /></svg>
      <svg v-else viewBox="0 0 10 10" aria-hidden="true">
        <rect x="0.5" y="2.5" width="7" height="7" rx="1" />
        <path d="M2.5 2.5V1.5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" />
      </svg>
    </button>
    <button type="button" class="wc close" aria-label="Cerrar" title="Cerrar" @click="win.close()">
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" /></svg>
    </button>
  </div>
</template>

<style scoped>
.controls {
  display: flex;
  height: 100%;
}

.wc {
  display: grid;
  place-items: center;
  width: 46px;
  height: 100%;
  border: 0;
  background: transparent;
  color: var(--text);
  transition: background var(--dur-fast);
}

.wc:hover {
  background: var(--hover);
}

.wc:active {
  background: var(--active);
}

.wc.close:hover {
  background: #c42b1c;
  color: #fff;
}

.wc.close:active {
  background: #b22a1b;
}

svg {
  width: 10px;
  height: 10px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1;
}

.wc:focus-visible {
  outline-offset: -2px;
  border-radius: 0;
}
</style>
