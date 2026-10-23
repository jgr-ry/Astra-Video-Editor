<script setup lang="ts">
import { computed, ref } from "vue";
import { ChevronRight, Folder, FolderPlus, Layers, LibraryBig, Plus, Star, Unlink } from "@lucide/vue";
import { useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import { useDialogs } from "@/stores/dialogs";
import { binTree, type LibraryScope } from "@/lib/library";
import type { Bin, Collection, Uuid } from "@/lib/types";
import { dragState } from "./useMediaDrag";
import { nextName } from "./mediaMenu";
import InlineRename from "./InlineRename.vue";
import * as flows from "@/lib/workflows";

const project = useProject();
const ui = useUi();
const dialogs = useDialogs();

const collapsed = ref<Set<Uuid>>(new Set());
const p = computed(() => project.project!);

const counts = computed(() => {
  const byBin = new Map<Uuid | null, number>();
  for (const m of project.media) byBin.set(m.binId, (byBin.get(m.binId) ?? 0) + 1);
  return byBin;
});

/** Carpetas visibles (las de carpetas plegadas se ocultan). */
const rows = computed(() => {
  const hidden = new Set<Uuid>();
  return binTree(p.value.bins).filter(({ bin }) => {
    if (bin.parentId && (hidden.has(bin.parentId) || collapsed.value.has(bin.parentId))) {
      hidden.add(bin.id);
      return false;
    }
    return true;
  });
});

const isActive = (s: LibraryScope) => JSON.stringify(s) === JSON.stringify(project.query.scope);
const isDropTarget = (key: string) => dragState.active && dragState.target === key;

function toggle(id: Uuid) {
  const next = new Set(collapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  collapsed.value = next;
}

async function newBin(parentId: Uuid | null) {
  const siblings = p.value.bins.filter((b) => b.parentId === parentId).map((b) => b.name);
  const id = await project.createBin(nextName("Carpeta nueva", siblings), parentId);
  if (id) {
    if (parentId) collapsed.value.delete(parentId);
    project.renamingId = id;
  }
}

async function newCollection() {
  const id = await project.createCollection(nextName("Colección", p.value.collections.map((c) => c.name)), []);
  if (id) project.renamingId = id;
}

async function confirmDeleteBin(bin: Bin) {
  const inside = project.media.filter((m) => m.binId === bin.id).length;
  if (inside > 0) {
    const ok = await dialogs.ask({
      title: `¿Eliminar la carpeta «${bin.name}»?`,
      message: `Sus ${inside} medio(s) y subcarpetas pasarán a la carpeta superior. No se borra ningún archivo.`,
      buttons: [
        { id: "cancel", label: "Cancelar" },
        { id: "delete", label: "Eliminar carpeta", kind: "danger" },
      ],
      cancelId: "cancel",
    });
    if (ok !== "delete") return;
  }
  await project.deleteBin(bin.id);
}

function binMenu(e: MouseEvent, bin: Bin) {
  const descendants = new Set<Uuid>([bin.id]);
  for (const r of binTree(p.value.bins)) if (r.bin.parentId && descendants.has(r.bin.parentId)) descendants.add(r.bin.id);
  ui.openContextMenu(e, [
    { id: "sub", label: "Nueva subcarpeta", run: () => void newBin(bin.id) },
    { id: "import", label: "Importar aquí…", run: () => { project.setScope({ kind: "bin", id: bin.id }); void flows.importDialog(); } },
    { id: "rename", label: "Cambiar nombre", separatorBefore: true, run: () => (project.renamingId = bin.id) },
    {
      id: "move",
      label: "Mover a",
      children: [
        { id: "root", label: "Raíz de la biblioteca", disabled: bin.parentId === null, run: () => void project.moveBin(bin.id, null) },
        ...binTree(p.value.bins)
          .filter((r) => !descendants.has(r.bin.id))
          .map((r) => ({ id: r.bin.id, label: `${" ".repeat(r.depth)}${r.bin.name}`, checked: bin.parentId === r.bin.id, run: () => void project.moveBin(bin.id, r.bin.id) })),
      ],
    },
    { id: "delete", label: "Eliminar carpeta", danger: true, separatorBefore: true, run: () => void confirmDeleteBin(bin) },
  ]);
}

function collectionMenu(e: MouseEvent, c: Collection) {
  ui.openContextMenu(e, [
    { id: "rename", label: "Cambiar nombre", run: () => (project.renamingId = c.id) },
    { id: "delete", label: "Eliminar colección", danger: true, separatorBefore: true, run: () => void project.deleteCollection(c.id) },
  ]);
}
</script>

<template>
  <nav class="tree" aria-label="Organización de la biblioteca">
    <button
      type="button"
      class="item"
      :class="{ active: isActive({ kind: 'all' }) }"
      @click="project.setScope({ kind: 'all' })"
    >
      <LibraryBig :size="15" /><span class="truncate">Todos los medios</span><span class="count num">{{ project.media.length }}</span>
    </button>
    <button
      type="button"
      class="item"
      :class="{ active: isActive({ kind: 'favorites' }) }"
      @click="project.setScope({ kind: 'favorites' })"
    >
      <Star :size="15" /><span class="truncate">Favoritos</span
      ><span class="count num">{{ project.media.filter((m) => m.favorite).length || "" }}</span>
    </button>
    <button
      v-if="project.missingCount"
      type="button"
      class="item warn"
      :class="{ active: isActive({ kind: 'missing' }) }"
      @click="project.setScope({ kind: 'missing' })"
    >
      <Unlink :size="15" /><span class="truncate">Ausentes</span><span class="count num">{{ project.missingCount }}</span>
    </button>

    <div class="section">
      <h3>Carpetas</h3>
      <button type="button" class="icon-btn add" title="Nueva carpeta" aria-label="Nueva carpeta" @click="newBin(null)"><FolderPlus /></button>
    </div>
    <button
      type="button"
      class="item"
      :class="{ active: isActive({ kind: 'bin', id: null }), drop: isDropTarget('bin:') }"
      data-drop-bin=""
      @click="project.setScope({ kind: 'bin', id: null })"
    >
      <Folder :size="15" /><span class="truncate">Raíz</span><span class="count num">{{ counts.get(null) || "" }}</span>
    </button>
    <div
      v-for="{ bin, depth, hasChildren } in rows"
      :key="bin.id"
      class="item"
      role="button"
      tabindex="0"
      :class="{ active: isActive({ kind: 'bin', id: bin.id }), drop: isDropTarget(`bin:${bin.id}`) }"
      :style="{ paddingLeft: `${8 + (depth + 1) * 12}px` }"
      :data-drop-bin="bin.id"
      @click="project.setScope({ kind: 'bin', id: bin.id })"
      @keydown.enter="project.setScope({ kind: 'bin', id: bin.id })"
      @keydown.f2.prevent="project.renamingId = bin.id"
      @contextmenu="binMenu($event, bin)"
      @dblclick="project.renamingId = bin.id"
    >
      <button
        v-if="hasChildren"
        type="button"
        class="chev"
        :class="{ open: !collapsed.has(bin.id) }"
        :aria-label="collapsed.has(bin.id) ? 'Desplegar' : 'Plegar'"
        @click.stop="toggle(bin.id)"
      >
        <ChevronRight :size="12" />
      </button>
      <Folder :size="15" />
      <InlineRename
        v-if="project.renamingId === bin.id"
        :value="bin.name"
        label="Nombre de la carpeta"
        @commit="(n) => { project.renamingId = null; void project.renameBin(bin.id, n); }"
        @cancel="project.renamingId = null"
      />
      <span v-else class="truncate">{{ bin.name }}</span>
      <span class="count num">{{ counts.get(bin.id) || "" }}</span>
    </div>

    <div class="section">
      <h3>Colecciones</h3>
      <button type="button" class="icon-btn add" title="Nueva colección" aria-label="Nueva colección" @click="newCollection"><Plus /></button>
    </div>
    <div
      v-for="c in p.collections"
      :key="c.id"
      class="item"
      role="button"
      tabindex="0"
      :class="{ active: isActive({ kind: 'collection', id: c.id }), drop: isDropTarget(`col:${c.id}`) }"
      :data-drop-collection="c.id"
      @click="project.setScope({ kind: 'collection', id: c.id })"
      @keydown.enter="project.setScope({ kind: 'collection', id: c.id })"
      @contextmenu="collectionMenu($event, c)"
      @dblclick="project.renamingId = c.id"
    >
      <Layers :size="15" />
      <InlineRename
        v-if="project.renamingId === c.id"
        :value="c.name"
        label="Nombre de la colección"
        @commit="(n) => { project.renamingId = null; void project.renameCollection(c.id, n); }"
        @cancel="project.renamingId = null"
      />
      <span v-else class="truncate">{{ c.name }}</span>
      <span class="count num">{{ c.mediaIds.length || "" }}</span>
    </div>
    <p v-if="!p.collections.length" class="hint faint">Agrupa medios de distintas carpetas sin moverlos.</p>
  </nav>
</template>

<style scoped>
.tree {
  display: flex;
  flex-direction: column;
  gap: 1px;
  height: 100%;
  overflow-y: auto;
  padding: 8px 6px 12px;
}

.item {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-height: 28px;
  padding: 0 8px;
  border: 0;
  border-radius: var(--r-control);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-12);
  text-align: left;
  position: relative;
}

.item > svg {
  flex: none;
}

.item:hover {
  background: var(--hover);
  color: var(--text);
}

.item.active {
  background: var(--active);
  color: var(--text);
}

.item.active > svg {
  color: var(--accent-text);
}

.item.drop {
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1px var(--accent);
  color: var(--text);
}

.item.warn > svg {
  color: var(--danger);
}

.count {
  margin-left: auto;
  color: var(--text-3);
  font-size: var(--fs-11);
}

.chev {
  position: absolute;
  left: calc(var(--indent, 0px));
  display: grid;
  place-items: center;
  width: 14px;
  height: 14px;
  margin-left: -16px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text-3);
  position: relative;
  transition: transform var(--dur-fast);
}

.chev.open {
  transform: rotate(90deg);
}

.section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 14px 0 2px;
  padding: 0 4px 0 8px;
}

h3 {
  color: var(--text-3);
  font-size: var(--fs-11);
  font-weight: var(--fw-medium);
}

.add {
  width: 22px;
  height: 22px;
}

.add svg {
  width: 14px;
  height: 14px;
}

.hint {
  padding: 4px 8px;
  font-size: var(--fs-11);
  line-height: var(--lh-tight);
}
</style>
