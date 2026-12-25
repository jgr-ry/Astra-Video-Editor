<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import type { MenuItem } from "@/stores/ui";
import { useUi } from "@/stores/ui";
import { useProject } from "@/stores/project";
import { useLayout } from "@/stores/layout";
import { useApp } from "@/stores/app";
import * as flows from "@/lib/workflows";
import MenuList from "@/components/common/MenuList.vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { RELEASES_URL } from "@/lib/updates";
import { useUpdates } from "@/stores/updates";

const emit = defineEmits<{ toggleFullscreen: [] }>();

const ui = useUi();
const updates = useUpdates();
const project = useProject();
const layout = useLayout();
const app = useApp();

const openMenu = ref<string | null>(null);
const bar = ref<HTMLElement | null>(null);

const menus = computed<Array<{ id: string; label: string; items: MenuItem[] }>>(() => {
  const open = project.isOpen;
  const snap = project.snapshot;
  return [
    {
      id: "file",
      label: "Archivo",
      items: [
        { id: "new", label: "Nuevo proyecto…", shortcut: "Ctrl+N", run: () => (ui.newProjectOpen = true) },
        { id: "open", label: "Abrir proyecto…", shortcut: "Ctrl+O", run: () => void flows.openProjectDialog() },
        {
          id: "recent",
          label: "Abrir reciente",
          children: app.recent.filter((r) => r.exists).slice(0, 10).map((r) => ({
            id: r.path,
            label: r.name,
            run: () => void flows.openProjectPath(r.path),
          })),
        },
        { id: "save", label: "Guardar", shortcut: "Ctrl+S", disabled: !open, separatorBefore: true, run: () => void flows.saveProject() },
        { id: "saveas", label: "Guardar como…", shortcut: "Ctrl+Mayús+S", disabled: !open, run: () => void flows.saveProjectAs() },
        { id: "dup", label: "Duplicar proyecto…", disabled: !open, run: () => void flows.duplicateProject() },
        { id: "export", label: "Exportar…", shortcut: "Ctrl+E", disabled: !open, separatorBefore: true, run: () => (ui.exportOpen = true) },
        { id: "import", label: "Importar medios…", shortcut: "Ctrl+I", disabled: !open, separatorBefore: true, run: () => void flows.importDialog() },
        { id: "importdir", label: "Importar carpeta…", disabled: !open, run: () => void flows.importFolderDialog() },
        { id: "subs-in", label: "Importar subtítulos (SRT, VTT)…", disabled: !open, run: () => void flows.importSubtitlesDialog() },
        { id: "subs-out", label: "Exportar subtítulos (SRT)…", disabled: !open, run: () => void flows.exportSubtitlesDialog() },
        { id: "collect", label: "Recopilar medios en la carpeta del proyecto…", disabled: !open || !project.media.length, run: () => void flows.collectMedia() },
        { id: "close", label: "Cerrar proyecto", shortcut: "Ctrl+W", disabled: !open, separatorBefore: true, run: () => void flows.closeProject() },
      ],
    },
    {
      id: "edit",
      label: "Editar",
      items: [
        { id: "undo", label: snap?.undoLabel ? `Deshacer: ${snap.undoLabel}` : "Deshacer", shortcut: "Ctrl+Z", disabled: !snap?.undoLabel, run: () => void project.undo() },
        { id: "redo", label: snap?.redoLabel ? `Rehacer: ${snap.redoLabel}` : "Rehacer", shortcut: "Ctrl+Y", disabled: !snap?.redoLabel, run: () => void project.redo() },
        { id: "selall", label: "Seleccionar todos los medios", shortcut: "Ctrl+A", disabled: !open, separatorBefore: true, run: () => project.selectAll() },
        { id: "prefs", label: "Preferencias…", shortcut: "Ctrl+,", separatorBefore: true, run: () => ui.openSettings() },
      ],
    },
    {
      id: "view",
      label: "Ver",
      items: [
        { id: "safe", label: "Guías de zona segura", checked: ui.safeAreas, disabled: !open, run: () => (ui.safeAreas = !ui.safeAreas) },
        { id: "tree", label: "Carpetas de la biblioteca", checked: layout.sizes.libraryTreeVisible, disabled: !open, run: () => (layout.sizes.libraryTreeVisible = !layout.sizes.libraryTreeVisible) },
        { id: "full", label: "Pantalla completa", shortcut: "F11", separatorBefore: true, run: () => emit("toggleFullscreen") },
        { id: "reset", label: "Restablecer distribución de paneles", run: () => layout.reset() },
        {
          id: "theme",
          label: "Tema",
          separatorBefore: true,
          children: (["dark", "light", "system"] as const).map((t) => ({
            id: t,
            label: t === "dark" ? "Oscuro" : t === "light" ? "Claro" : "Según el sistema",
            checked: app.settings.theme === t,
            run: () => void app.updateSettings({ theme: t }),
          })),
        },
      ],
    },
    {
      id: "help",
      label: "Ayuda",
      items: [
        { id: "start", label: "Primeros pasos", run: () => (ui.gettingStartedOpen = true) },
        { id: "keys", label: "Atajos de teclado", shortcut: "F1", run: () => (ui.shortcutsOpen = true) },
        { id: "guide", label: "Guía de uso en línea", run: () => void openUrl(`${RELEASES_URL.replace("/releases", "")}/blob/main/docs/USER_GUIDE.md`) },
        { id: "updates", label: "Buscar actualizaciones…", separatorBefore: true, run: () => { ui.openSettings("updates"); void updates.check(); } },
        { id: "about", label: "Acerca de Astra", run: () => ui.openSettings("about") },
      ],
    },
  ];
});

function toggle(id: string) {
  openMenu.value = openMenu.value === id ? null : id;
  if (openMenu.value) {
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("keydown", onEsc, true);
  }
}

function close() {
  openMenu.value = null;
  window.removeEventListener("pointerdown", outside, true);
  window.removeEventListener("keydown", onEsc, true);
}

function outside(e: PointerEvent) {
  if (bar.value && !bar.value.contains(e.target as Node)) close();
}

function onEsc(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.stopPropagation();
    close();
  }
}

onBeforeUnmount(close);
</script>

<template>
  <nav ref="bar" class="menubar" aria-label="Menú principal">
    <div v-for="m in menus" :key="m.id" class="menu-root">
      <button
        type="button"
        class="menu-btn"
        :class="{ open: openMenu === m.id }"
        :aria-expanded="openMenu === m.id"
        aria-haspopup="menu"
        @click="toggle(m.id)"
        @mouseenter="openMenu && openMenu !== m.id && (openMenu = m.id)"
      >
        {{ m.label }}
      </button>
      <div v-if="openMenu === m.id" class="dropdown">
        <MenuList :items="m.items" @done="close" />
      </div>
    </div>
  </nav>
</template>

<style scoped>
.menubar {
  display: flex;
  align-items: center;
  gap: 2px;
}

.menu-root {
  position: relative;
}

.menu-btn {
  height: 28px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--r-control);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-13);
}

.menu-btn:hover,
.menu-btn.open {
  background: var(--hover);
  color: var(--text);
}

.dropdown {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  z-index: 70;
}
</style>
