<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { Redo2, Settings2, Undo2, Upload } from "@lucide/vue";
import { useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import MenuBar from "./MenuBar.vue";
import JobsMenu from "./JobsMenu.vue";
import WindowControls from "./WindowControls.vue";
import AstraMark from "./AstraMark.vue";

const emit = defineEmits<{ toggleFullscreen: [] }>();

const project = useProject();
const ui = useUi();

const editing = ref(false);
const draft = ref("");
const input = ref<HTMLInputElement | null>(null);

const status = computed(() => {
  const s = project.snapshot;
  if (!s) return null;
  if (!s.path) return { text: "Sin guardar", kind: "warn" };
  return s.dirty ? { text: "Cambios sin guardar", kind: "warn" } : { text: "Guardado", kind: "ok" };
});

async function startRename() {
  if (!project.project) return;
  draft.value = project.project.name;
  editing.value = true;
  await nextTick();
  input.value?.select();
}

async function commit() {
  if (!editing.value) return;
  editing.value = false;
  const name = draft.value.trim();
  if (name && name !== project.project?.name) await project.rename(name);
}
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <div class="left" data-tauri-drag-region>
      <AstraMark class="mark" />
      <MenuBar @toggle-fullscreen="emit('toggleFullscreen')" />
    </div>

    <div v-if="project.project" class="center" data-tauri-drag-region>
      <input
        v-if="editing"
        ref="input"
        v-model="draft"
        class="name-input"
        aria-label="Nombre del proyecto"
        maxlength="200"
        @keydown.enter="commit"
        @keydown.escape="editing = false"
        @blur="commit"
      />
      <button v-else type="button" class="name" title="Renombrar proyecto" @click="startRename">
        {{ project.project.name }}
      </button>
      <span v-if="status" class="status" :class="status.kind">
        <span class="dot" aria-hidden="true" />{{ status.text }}
      </span>
    </div>

    <div class="right">
      <template v-if="project.isOpen">
        <button
          type="button"
          class="icon-btn"
          :disabled="!project.snapshot?.undoLabel"
          :title="project.snapshot?.undoLabel ? `Deshacer: ${project.snapshot.undoLabel} (Ctrl+Z)` : 'Nada que deshacer'"
          aria-label="Deshacer"
          @click="project.undo()"
        >
          <Undo2 />
        </button>
        <button
          type="button"
          class="icon-btn"
          :disabled="!project.snapshot?.redoLabel"
          :title="project.snapshot?.redoLabel ? `Rehacer: ${project.snapshot.redoLabel} (Ctrl+Y)` : 'Nada que rehacer'"
          aria-label="Rehacer"
          @click="project.redo()"
        >
          <Redo2 />
        </button>
        <span class="divider" aria-hidden="true" />
      </template>
      <JobsMenu />
      <button
        v-if="project.isOpen"
        type="button"
        class="btn small primary export"
        title="Exportar el vídeo (Ctrl+E)"
        @click="ui.exportOpen = true"
      >
        <Upload :size="14" />Exportar
      </button>
      <button type="button" class="icon-btn" title="Preferencias (Ctrl+,)" aria-label="Preferencias" @click="ui.openSettings()">
        <Settings2 />
      </button>
      <WindowControls class="window-controls" />
    </div>
  </header>
</template>

<style scoped>
.export {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin: 0 4px;
}

.titlebar {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  height: var(--titlebar-h);
  padding-left: 10px;
  background: var(--chrome);
  position: relative;
  z-index: 60;
}

.left,
.right {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 100%;
  min-width: 0;
}

.right {
  justify-content: flex-end;
}

.mark {
  width: 20px;
  height: 20px;
  margin-right: 8px;
  flex: none;
}

.center {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  max-width: 46vw;
}

.name {
  max-width: 360px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 3px 8px;
  border: 0;
  border-radius: var(--r-control);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-13);
  font-weight: var(--fw-medium);
}

.name:hover {
  background: var(--hover);
}

.name-input {
  width: 280px;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--accent);
  border-radius: var(--r-control);
  background: var(--stage);
  outline: none;
  font-size: var(--fs-13);
  font-weight: var(--fw-medium);
  text-align: center;
}

.status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--text-3);
  font-size: var(--fs-12);
  white-space: nowrap;
}

.dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}

.status.ok .dot {
  background: var(--ok);
}

.status.warn .dot {
  background: var(--warn);
}

.divider {
  width: 1px;
  height: 16px;
  margin: 0 4px;
  background: var(--line-strong);
}

.window-controls {
  margin-left: 6px;
}
</style>
