<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { ArrowDownWideNarrow, ArrowUpNarrowWide, FolderInput, LayoutGrid, List, PanelLeft, Plus, Search, X } from "@lucide/vue";
import { useProject } from "@/stores/project";
import { useLayout } from "@/stores/layout";
import { useUi } from "@/stores/ui";
import { useJobs } from "@/stores/jobs";
import { useTimeline } from "@/stores/timeline";
import { combo, isTyping } from "@/lib/keys";
import type { SortKey } from "@/lib/library";
import type { MediaItem, Uuid } from "@/lib/types";
import * as flows from "@/lib/workflows";
import LibraryTree from "./LibraryTree.vue";
import MediaCard from "./MediaCard.vue";
import MediaRow from "./MediaRow.vue";
import Splitter from "@/components/workspace/Splitter.vue";
import { mediaMenu } from "./mediaMenu";
import { dragState, startMediaDrag } from "./useMediaDrag";

const project = useProject();
const layout = useLayout();
const ui = useUi();
const jobs = useJobs();
const timeline = useTimeline();
const s = layout.sizes;

const content = ref<HTMLElement | null>(null);
const searchInput = ref<HTMLInputElement | null>(null);

const SORTS: Array<{ key: SortKey; label: string }> = [
  { key: "name", label: "Nombre" },
  { key: "imported", label: "Fecha de importación" },
  { key: "duration", label: "Duración" },
  { key: "size", label: "Tamaño" },
  { key: "kind", label: "Tipo" },
];

const scopeTitle = computed(() => {
  const sc = project.query.scope;
  const p = project.project;
  if (!p) return "";
  switch (sc.kind) {
    case "all":
      return "Todos los medios";
    case "favorites":
      return "Favoritos";
    case "missing":
      return "Medios ausentes";
    case "bin":
      return sc.id ? p.bins.find((b) => b.id === sc.id)?.name ?? "Carpeta" : "Raíz";
    case "collection":
      return p.collections.find((c) => c.id === sc.id)?.name ?? "Colección";
  }
  return "";
});

const importing = computed(() => jobs.active.some((j) => j.kind === "import"));
const filtered = computed(() => project.query.search.trim() !== "" || project.query.kind !== "all");

let treeStart = 0;

const sortLabel = computed(() => SORTS.find((o) => o.key === project.query.sort)?.label ?? "Nombre");

function openSortMenu(e: MouseEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  const fake = new MouseEvent("contextmenu", { clientX: r.left, clientY: r.bottom + 4 });
  ui.openContextMenu(fake, [
    ...SORTS.map((o) => ({ id: o.key, label: o.label, checked: project.query.sort === o.key, run: () => (project.query.sort = o.key) })),
    { id: "asc", label: "Ascendente", separatorBefore: true, checked: !project.query.descending, run: () => (project.query.descending = false) },
    { id: "desc", label: "Descendente", checked: project.query.descending, run: () => (project.query.descending = true) },
  ]);
}

function onItemClick(e: MouseEvent, m: MediaItem) {
  if (e.shiftKey) project.select(m.id, "range");
  else if (e.ctrlKey || e.metaKey) project.select(m.id, "toggle");
  else {
    project.select(m.id);
    // Un clic muestra el medio en el monitor (como en los editores profesionales).
    project.preview(m.id);
    timeline.monitor = "source";
  }
}

function onItemPointerDown(e: PointerEvent, m: MediaItem) {
  if (e.button !== 0 || project.renamingId) return;
  const ids = project.selection.includes(m.id) ? project.selection : [m.id];
  const label = ids.length === 1 ? m.name : `${ids.length} medios`;
  startMediaDrag(e, ids, label);
}

function onItemContext(e: MouseEvent, m: MediaItem) {
  if (!project.selection.includes(m.id)) project.select(m.id);
  ui.openContextMenu(e, mediaMenu(project.selectedMedia));
}

function onBackgroundContext(e: MouseEvent) {
  ui.openContextMenu(e, [
    { id: "import", label: "Importar medios…", shortcut: "Ctrl+I", run: () => void flows.importDialog() },
    { id: "importdir", label: "Importar carpeta…", run: () => void flows.importFolderDialog() },
    { id: "selall", label: "Seleccionar todo", shortcut: "Ctrl+A", separatorBefore: true, disabled: !project.visibleMedia.length, run: () => project.selectAll() },
  ]);
}

async function commitRename(id: Uuid, name: string) {
  project.renamingId = null;
  await project.renameMedia(id, name);
  content.value?.focus();
}

/** Navegación con flechas en la cuadrícula (calcula columnas por posición). */
function move(delta: "left" | "right" | "up" | "down", extend: boolean) {
  const list = project.visibleMedia;
  if (!list.length) return;
  const current = project.selection[project.selection.length - 1];
  let i = current ? list.findIndex((m) => m.id === current) : -1;
  let cols = 1;
  if (s.libraryView === "grid" && content.value) {
    const cards = content.value.querySelectorAll<HTMLElement>("[data-media-id]");
    const top = cards[0]?.offsetTop;
    cols = Math.max(1, [...cards].filter((c) => c.offsetTop === top).length);
  }
  const step = { left: -1, right: 1, up: -cols, down: cols }[delta];
  i = i < 0 ? 0 : Math.min(list.length - 1, Math.max(0, i + step));
  const target = list[i]!;
  project.select(target.id, extend ? "range" : "replace");
  if (!extend) project.preview(target.id);
  void nextTick(() => content.value?.querySelector(`[data-media-id="${target.id}"]`)?.scrollIntoView({ block: "nearest" }));
}

function onKey(e: KeyboardEvent) {
  if (isTyping(e)) return;
  const k = combo(e);
  const sel = project.selectedMedia;
  const handlers: Record<string, (() => void) | undefined> = {
    ArrowLeft: () => move("left", false),
    ArrowRight: () => move("right", false),
    ArrowUp: () => move("up", false),
    ArrowDown: () => move("down", false),
    "Shift+ArrowLeft": () => move("left", true),
    "Shift+ArrowRight": () => move("right", true),
    "Shift+ArrowUp": () => move("up", true),
    "Shift+ArrowDown": () => move("down", true),
    "Ctrl+A": () => project.selectAll(),
    Escape: sel.length ? () => project.clearSelection() : undefined,
    Enter: sel.length === 1 ? () => project.preview(sel[0]!.id) : undefined,
    F2: sel.length === 1 ? () => (project.renamingId = sel[0]!.id) : undefined,
    F: sel.length ? () => void project.setFavorite(sel.map((m) => m.id), !sel.every((m) => m.favorite)) : undefined,
    Delete: sel.length ? () => void project.removeMedia(sel.map((m) => m.id)) : undefined,
    "Ctrl+F": () => searchInput.value?.focus(),
    "+": sel.length ? () => void timeline.addMedia(sel.map((m) => m.id), "playhead") : undefined,
    "=": sel.length ? () => void timeline.addMedia(sel.map((m) => m.id), "playhead") : undefined,
  };
  const h = handlers[k];
  if (h) {
    e.preventDefault();
    e.stopPropagation();
    h();
  }
}

// Al cambiar de carpeta o filtro, vuelve arriba.
watch(
  () => [project.query.scope, project.query.kind],
  () => content.value?.scrollTo({ top: 0 }),
);
</script>

<template>
  <section class="library" aria-label="Biblioteca multimedia">
    <header class="toolbar">
      <button
        type="button"
        class="icon-btn"
        :aria-pressed="s.libraryTreeVisible"
        title="Mostrar carpetas y colecciones"
        aria-label="Mostrar carpetas y colecciones"
        @click="s.libraryTreeVisible = !s.libraryTreeVisible"
      >
        <PanelLeft />
      </button>
      <label class="search">
        <Search :size="14" class="s-icon" />
        <input
          ref="searchInput"
          v-model="project.query.search"
          type="search"
          placeholder="Buscar en la biblioteca"
          aria-label="Buscar en la biblioteca"
          @keydown.escape="project.query.search = ''; content?.focus()"
        />
        <button v-if="project.query.search" type="button" class="clear" aria-label="Borrar búsqueda" @click="project.query.search = ''">
          <X :size="12" />
        </button>
      </label>
      <button type="button" class="btn primary small" title="Importar medios (Ctrl+I)" @click="flows.importDialog()">
        <Plus />Importar
      </button>
    </header>

    <div class="body" :style="{ gridTemplateColumns: s.libraryTreeVisible ? `${s.libraryTree}px 4px 1fr` : '1fr' }">
      <template v-if="s.libraryTreeVisible">
        <LibraryTree class="tree" />
        <Splitter
          direction="col"
          label="Ancho de las carpetas"
          @start="treeStart = s.libraryTree"
          @drag="(d) => layout.set('libraryTree', treeStart + d)"
          @nudge="(d) => layout.set('libraryTree', s.libraryTree + d)"
          @reset="layout.resetOne('libraryTree')"
        />
      </template>

      <div class="main">
        <div class="subbar">
          <h2 class="truncate">{{ scopeTitle }}</h2>
          <span class="faint num count">{{ project.visibleMedia.length }}</span>
          <div class="spacer" />
          <button
            type="button"
            class="icon-btn"
            :title="`Ordenar por ${sortLabel.toLowerCase()} (${project.query.descending ? 'descendente' : 'ascendente'})`"
            aria-label="Ordenar"
            @click="openSortMenu"
          >
            <ArrowDownWideNarrow v-if="project.query.descending" />
            <ArrowUpNarrowWide v-else />
          </button>
          <div class="segmented" role="group" aria-label="Vista">
            <button type="button" :aria-pressed="s.libraryView === 'grid'" title="Cuadrícula" aria-label="Cuadrícula" @click="s.libraryView = 'grid'">
              <LayoutGrid />
            </button>
            <button type="button" :aria-pressed="s.libraryView === 'list'" title="Lista" aria-label="Lista" @click="s.libraryView = 'list'">
              <List />
            </button>
          </div>
        </div>
        <div class="filters" role="group" aria-label="Tipo de medio">
          <button
            v-for="k in (['all', 'video', 'audio', 'image'] as const)"
            :key="k"
            type="button"
            class="chip"
            :aria-pressed="project.query.kind === k"
            @click="project.query.kind = k"
          >
            {{ k === "all" ? "Todo" : k === "video" ? "Vídeo" : k === "audio" ? "Audio" : "Imágenes" }}
          </button>
        </div>

        <div
          ref="content"
          class="content"
          :class="s.libraryView"
          tabindex="0"
          role="listbox"
          aria-multiselectable="true"
          :aria-label="scopeTitle"
          :style="{ '--thumb': `${s.thumbSize}px` }"
          @keydown="onKey"
          @click.self="project.clearSelection()"
          @contextmenu.self="onBackgroundContext"
        >
          <template v-if="project.visibleMedia.length">
            <template v-if="s.libraryView === 'grid'">
              <MediaCard
                v-for="m in project.visibleMedia"
                :key="m.id"
                :item="m"
                :runtime="project.runtime[m.id]"
                :selected="project.selection.includes(m.id)"
                :previewing="project.previewId === m.id"
                :renaming="project.renamingId === m.id"
                @click="onItemClick($event, m)"
                @dblclick="project.renamingId = m.id"
                @pointerdown="onItemPointerDown($event, m)"
                @contextmenu="onItemContext($event, m)"
                @rename="(n) => commitRename(m.id, n)"
                @cancel-rename="project.renamingId = null"
                @add="timeline.addMedia([m.id], 'playhead')"
              />
            </template>
            <template v-else>
              <MediaRow
                v-for="m in project.visibleMedia"
                :key="m.id"
                :item="m"
                :runtime="project.runtime[m.id]"
                :selected="project.selection.includes(m.id)"
                :previewing="project.previewId === m.id"
                :renaming="project.renamingId === m.id"
                @click="onItemClick($event, m)"
                @dblclick="project.renamingId = m.id"
                @pointerdown="onItemPointerDown($event, m)"
                @contextmenu="onItemContext($event, m)"
                @rename="(n) => commitRename(m.id, n)"
                @cancel-rename="project.renamingId = null"
              />
            </template>
          </template>

          <div v-else-if="filtered" class="empty">
            <p>Nada coincide con la búsqueda.</p>
            <button type="button" class="btn small" @click="project.query.search = ''; project.query.kind = 'all'">Quitar filtros</button>
          </div>
          <div v-else-if="project.media.length === 0" class="empty first">
            <FolderInput :size="28" class="faint" />
            <p class="e-title">{{ importing ? "Importando…" : "Importa tus primeros medios" }}</p>
            <p class="faint">Arrastra vídeos, audio o imágenes a esta ventana, o elígelos desde el disco.</p>
            <div class="e-actions">
              <button type="button" class="btn primary" @click="flows.importDialog()"><Plus />Importar medios</button>
              <button type="button" class="btn" @click="flows.importFolderDialog()">Importar carpeta</button>
            </div>
          </div>
          <div v-else class="empty">
            <p class="faint">
              {{ project.query.scope.kind === "collection" ? "Arrastra medios aquí desde otra carpeta o usa «Añadir a la colección»." : "No hay medios aquí." }}
            </p>
          </div>
        </div>

        <footer v-if="s.libraryView === 'grid' && project.visibleMedia.length" class="footer">
          <span class="faint num">{{ project.selection.length ? `${project.selection.length} seleccionado(s)` : "" }}</span>
          <input
            v-model.number="s.thumbSize"
            type="range"
            :min="88"
            :max="220"
            step="4"
            class="zoom"
            aria-label="Tamaño de las miniaturas"
            title="Tamaño de las miniaturas"
          />
        </footer>
      </div>
    </div>

    <Teleport to="body">
      <div v-if="dragState.active" class="drag-ghost" :style="{ left: `${dragState.x + 12}px`, top: `${dragState.y + 12}px` }">
        {{ dragState.label }}
      </div>
    </Teleport>
  </section>
</template>

<style scoped>
.library {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 8px 8px 6px;
  border-bottom: 1px solid var(--line);
}

.search {
  position: relative;
  flex: 1;
  min-width: 0;
}

.s-icon {
  position: absolute;
  left: 9px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--text-3);
  pointer-events: none;
}

.search input {
  width: 100%;
  height: 28px;
  padding: 0 26px 0 28px;
  border: 1px solid transparent;
  border-radius: var(--r-control);
  background: var(--stage);
  outline: none;
  font-size: var(--fs-12);
}

:root[data-theme="light"] .search input {
  background: var(--chrome);
}

.search input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.search input::-webkit-search-cancel-button {
  display: none;
}

.clear {
  position: absolute;
  right: 5px;
  top: 50%;
  transform: translateY(-50%);
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  border: 0;
  border-radius: 50%;
  background: var(--active);
  color: var(--text-2);
}

.body {
  display: grid;
  min-height: 0;
}

.tree {
  border-right: 1px solid var(--line);
  min-width: 0;
}

.main {
  display: grid;
  grid-template-rows: auto auto minmax(0, 1fr) auto;
  min-width: 0;
  min-height: 0;
}

.subbar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 8px 6px 12px;
  min-width: 0;
}

h2 {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
  min-width: 0;
}

.count {
  font-size: var(--fs-12);
}

.spacer {
  flex: 1;
}

.sort-btn {
  max-width: 150px;
  min-width: 0;
  color: var(--text-2);
  font-weight: var(--fw-regular);
}

.filters {
  display: flex;
  gap: 4px;
  padding: 0 8px 6px 10px;
  overflow-x: auto;
}

.chip {
  height: 24px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-12);
  white-space: nowrap;
}

.chip:hover {
  background: var(--hover);
  color: var(--text);
}

.chip[aria-pressed="true"] {
  border-color: transparent;
  background: var(--active);
  color: var(--text);
}

.content {
  overflow-y: auto;
  padding: 4px 8px 12px;
  outline: none;
  align-content: start;
}

.content.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(var(--thumb), 1fr));
  gap: 4px;
}

.content.list {
  display: grid;
  gap: 1px;
}

.content:focus-visible {
  box-shadow: inset 0 0 0 2px var(--accent-soft);
}

.empty {
  grid-column: 1 / -1;
  display: grid;
  justify-items: center;
  gap: 8px;
  padding: 48px 16px;
  text-align: center;
  color: var(--text-2);
}

.empty.first {
  padding-top: 64px;
}

.e-title {
  color: var(--text);
  font-size: var(--fs-15);
  font-weight: var(--fw-medium);
}

.e-actions {
  display: flex;
  gap: 8px;
  margin-top: 8px;
}

.footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 30px;
  padding: 0 12px;
  border-top: 1px solid var(--line);
  font-size: var(--fs-11);
}

.zoom {
  width: 110px;
  accent-color: var(--accent);
}

.drag-ghost {
  position: fixed;
  z-index: 100;
  max-width: 240px;
  padding: 4px 10px;
  border-radius: var(--r-control);
  background: var(--accent);
  color: var(--on-accent);
  font-size: var(--fs-12);
  font-weight: var(--fw-medium);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
  box-shadow: var(--shadow-pop);
}
</style>
