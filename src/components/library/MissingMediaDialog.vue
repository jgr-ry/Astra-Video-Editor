<script setup lang="ts">
import { computed } from "vue";
import { Unlink, CircleCheck } from "@lucide/vue";
import Modal from "@/components/common/Modal.vue";
import { useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import { useJobs } from "@/stores/jobs";
import * as flows from "@/lib/workflows";

const project = useProject();
const ui = useUi();
const jobs = useJobs();

// Los medios se siguen mostrando aunque se reubiquen mientras el diálogo está abierto.
const items = computed(() => ui.missingDialog.ids.map((id) => project.mediaById.get(id)).filter((m) => !!m));
const remaining = computed(() => items.value.filter((m) => !project.runtime[m.id]?.online).length);
const searching = computed(() => jobs.active.some((j) => j.kind === "relink"));

function close() {
  ui.missingDialog = { open: false, ids: [] };
}
</script>

<template>
  <Modal title="Faltan archivos de este proyecto" :width="560" @close="close">
    <p class="intro">
      {{ remaining === 0 ? "Todos los medios se han localizado. Guarda el proyecto para conservar las rutas nuevas." :
        `No se encuentran ${remaining} archivo(s) en su ubicación original. Los clips se conservan en el proyecto; localízalos para seguir trabajando con ellos.` }}
    </p>
    <ul class="list">
      <li v-for="m in items" :key="m.id" :class="{ ok: project.runtime[m.id]?.online }">
        <CircleCheck v-if="project.runtime[m.id]?.online" :size="15" class="ic ok-ic" />
        <Unlink v-else :size="15" class="ic" />
        <div class="info">
          <span class="truncate name">{{ m.name }}</span>
          <span class="truncate faint path">{{ m.path }}</span>
        </div>
        <button v-if="!project.runtime[m.id]?.online" type="button" class="btn small" @click="flows.relinkMedia(m.id)">Localizar…</button>
      </li>
    </ul>
    <template #footer>
      <button type="button" class="btn" @click="close">{{ remaining === 0 ? "Cerrar" : "Más tarde" }}</button>
      <button v-if="remaining > 0" type="button" class="btn primary" :disabled="searching" @click="flows.searchMissingDialog()">
        {{ searching ? "Buscando…" : "Buscar en una carpeta…" }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.intro {
  margin-bottom: 12px;
  color: var(--text-2);
}

.list {
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 300px;
  overflow-y: auto;
  border-radius: var(--r-control);
  border: 1px solid var(--line);
}

li {
  display: grid;
  grid-template-columns: 18px minmax(0, 1fr) auto;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
}

li + li {
  border-top: 1px solid var(--line);
}

.ic {
  color: var(--danger);
}

.ok-ic {
  color: var(--ok);
}

.info {
  display: grid;
  min-width: 0;
}

.name {
  font-weight: var(--fw-medium);
}

.path {
  font-size: var(--fs-11);
}
</style>
