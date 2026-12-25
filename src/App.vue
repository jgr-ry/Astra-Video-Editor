<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, events } from "@/lib/api";
import { combo, isTyping, modalOpen } from "@/lib/keys";
import * as flows from "@/lib/workflows";
import { useApp } from "@/stores/app";
import { useJobs } from "@/stores/jobs";
import { useNotices } from "@/stores/notices";
import { useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import { useUpdates } from "@/stores/updates";
import TitleBar from "@/components/shell/TitleBar.vue";
import WelcomeScreen from "@/components/welcome/WelcomeScreen.vue";
import Workspace from "@/components/workspace/Workspace.vue";
import DialogHost from "@/components/common/DialogHost.vue";
import ToastHost from "@/components/common/ToastHost.vue";
import ContextMenu from "@/components/common/ContextMenu.vue";
import NewProjectDialog from "@/components/welcome/NewProjectDialog.vue";
import SettingsDialog from "@/components/settings/SettingsDialog.vue";
import ExportDialog from "@/components/export/ExportDialog.vue";
import ShortcutsDialog from "@/components/help/ShortcutsDialog.vue";
import GettingStartedDialog from "@/components/help/GettingStartedDialog.vue";
import MissingMediaDialog from "@/components/library/MissingMediaDialog.vue";
import { FileDown, LoaderCircle } from "@lucide/vue";

const app = useApp();
const project = useProject();
const jobs = useJobs();
const notices = useNotices();
const ui = useUi();
const updates = useUpdates();

const dropActive = ref(false);
const unlisten: UnlistenFn[] = [];

async function toggleFullscreen() {
  const win = getCurrentWindow();
  await win.setFullscreen(!(await win.isFullscreen()));
}

/** Atajos globales del menú (funcionan aunque el foco esté en cualquier panel). */
function onKeydown(e: KeyboardEvent) {
  if (modalOpen()) return;
  const k = combo(e);
  const typing = isTyping(e);
  const open = project.isOpen;
  const actions: Record<string, (() => void) | undefined> = {
    "Ctrl+N": () => (ui.newProjectOpen = true),
    "Ctrl+O": () => void flows.openProjectDialog(),
    "Ctrl+S": open ? () => void flows.saveProject() : undefined,
    "Ctrl+Shift+S": open ? () => void flows.saveProjectAs() : undefined,
    "Ctrl+E": open ? () => (ui.exportOpen = true) : undefined,
    "Ctrl+I": open ? () => void flows.importDialog() : undefined,
    "Ctrl+W": open ? () => void flows.closeProject() : undefined,
    "Ctrl+,": () => ui.openSettings(),
    "F11": () => void toggleFullscreen(),
    "F1": () => (ui.shortcutsOpen = true),
    // Deshacer/rehacer del proyecto; dentro de un campo de texto, los del campo.
    "Ctrl+Z": open && !typing ? () => void project.undo() : undefined,
    "Ctrl+Y": open && !typing ? () => void project.redo() : undefined,
    "Ctrl+Shift+Z": open && !typing ? () => void project.redo() : undefined,
  };
  const action = actions[k];
  if (action) {
    e.preventDefault();
    action();
  }
}

async function onDrop(paths: string[]) {
  const projectFile = paths.find((p) => p.toLowerCase().endsWith(".astra"));
  if (projectFile) {
    await flows.openProjectPath(projectFile);
    return;
  }
  if (!project.isOpen) {
    notices.push({ level: "info", title: "Crea o abre un proyecto para importar medios" });
    return;
  }
  await flows.importPaths(paths);
}

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  try {
    unlisten.push(
      await events.onJob((e) => jobs.apply(e)),
      await events.onProjectChanged((rev) => project.scheduleRefresh(rev)),
      await events.onNotice((n) => notices.push({ level: n.level, title: n.title, detail: n.detail })),
      await events.onCloseRequested(() => void flows.handleCloseRequested()),
      await getCurrentWebview().onDragDropEvent((e) => {
        const t = e.payload.type;
        if (t === "enter" || t === "over") dropActive.value = true;
        else if (t === "leave") dropActive.value = false;
        else if (t === "drop") {
          dropActive.value = false;
          void onDrop(e.payload.paths);
        }
      }),
    );
    await app.init();
    // Tras recargar la interfaz, el núcleo puede tener un proyecto abierto.
    project.apply(await api.snapshot());
    for (const j of await api.listJobs()) {
      if (j.state === "queued" || j.state === "running") jobs.apply({ type: "queued", ...j });
    }
    const startup = await api.takeStartupFile();
    if (startup) await flows.openProjectPath(startup);
    unlisten.push(await updates.start());
  } catch (e) {
    notices.error(e, "Astra no pudo iniciarse correctamente");
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  unlisten.forEach((u) => u());
});
</script>

<template>
  <div class="app-root">
    <TitleBar @toggle-fullscreen="toggleFullscreen" />
    <main class="app-main">
      <template v-if="app.ready">
        <Workspace v-if="project.isOpen" />
        <WelcomeScreen v-else />
      </template>
    </main>

    <Transition name="fade">
      <div v-if="dropActive" class="drop-overlay" aria-hidden="true">
        <div class="drop-card">
          <FileDown :size="28" />
          <p v-if="project.isOpen">Suelta para importar en la biblioteca</p>
          <p v-else>Suelta un proyecto .astra para abrirlo</p>
        </div>
      </div>
    </Transition>

    <div v-if="ui.busy" class="busy" role="status" data-modal>
      <LoaderCircle class="spin" :size="22" />
      <span>{{ ui.busy }}</span>
    </div>

    <NewProjectDialog v-if="ui.newProjectOpen" @close="ui.newProjectOpen = false" />
    <SettingsDialog v-if="ui.settingsOpen" @close="ui.settingsOpen = false" />
    <ExportDialog v-if="ui.exportOpen" @close="ui.exportOpen = false" />
    <ShortcutsDialog v-if="ui.shortcutsOpen" @close="ui.shortcutsOpen = false" />
    <GettingStartedDialog v-if="ui.gettingStartedOpen" @close="ui.gettingStartedOpen = false" />
    <MissingMediaDialog v-if="ui.missingDialog.open" />
    <DialogHost />
    <ContextMenu />
    <ToastHost />
  </div>
</template>

<style scoped>
.app-root {
  display: grid;
  grid-template-rows: var(--titlebar-h) 1fr;
  height: 100%;
  background: var(--chrome);
}

.app-main {
  min-height: 0;
  position: relative;
}

.drop-overlay {
  position: fixed;
  inset: var(--titlebar-h) 0 0 0;
  z-index: 50;
  display: grid;
  place-items: center;
  background: var(--scrim);
  pointer-events: none;
}

.drop-card {
  display: grid;
  justify-items: center;
  gap: var(--sp-3);
  padding: var(--sp-8) var(--sp-10);
  border: 1.5px dashed var(--accent);
  border-radius: var(--r-dialog);
  background: var(--panel);
  color: var(--accent-text);
  font-size: var(--fs-15);
  font-weight: var(--fw-medium);
}

.busy {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-3);
  background: var(--scrim);
  color: var(--text);
  font-size: var(--fs-15);
}

.spin {
  animation: spin 0.9s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity var(--dur-med);
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
