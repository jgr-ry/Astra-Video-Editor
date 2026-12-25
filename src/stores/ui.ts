import { defineStore } from "pinia";
import { ref, shallowRef } from "vue";
import type { Uuid } from "@/lib/types";

export interface MenuItem {
  id: string;
  label: string;
  shortcut?: string;
  disabled?: boolean;
  danger?: boolean;
  checked?: boolean;
  separatorBefore?: boolean;
  children?: MenuItem[];
  run?: () => void;
}

export interface ContextMenuState {
  x: number;
  y: number;
  items: MenuItem[];
}

/** Estado transitorio de la interfaz (diálogos abiertos, menú contextual…). */
export const useUi = defineStore("ui", () => {
  const newProjectOpen = ref(false);
  const exportOpen = ref(false);
  const shortcutsOpen = ref(false);
  const gettingStartedOpen = ref(false);
  const settingsOpen = ref(false);
  const settingsSection = ref<"appearance" | "projects" | "storage" | "updates" | "about">("appearance");
  const missingDialog = ref<{ open: boolean; ids: Uuid[] }>({ open: false, ids: [] });
  const contextMenu = shallowRef<ContextMenuState | null>(null);
  const safeAreas = ref(false);
  const busy = ref<string | null>(null);

  function openContextMenu(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    contextMenu.value = { x: e.clientX, y: e.clientY, items };
  }

  function openSettings(section: typeof settingsSection.value = "appearance") {
    settingsSection.value = section;
    settingsOpen.value = true;
  }

  return { newProjectOpen, exportOpen, shortcutsOpen, gettingStartedOpen, settingsOpen, settingsSection, missingDialog, contextMenu, safeAreas, busy, openContextMenu, openSettings };
});
