<script setup lang="ts">
import { computed } from "vue";
import { FolderOpen, History, Plus, TriangleAlert } from "@lucide/vue";
import { useApp } from "@/stores/app";
import { useUi } from "@/stores/ui";
import { formatRelative } from "@/lib/format";
import { formatFps } from "@/lib/timecode";
import * as flows from "@/lib/workflows";
import type { RecentProject } from "@/lib/types";
import AstraMark from "@/components/shell/AstraMark.vue";
import AspectGlyph from "./AspectGlyph.vue";

const app = useApp();
const ui = useUi();

const quickTemplates = computed(() => app.templates.filter((t) => ["hd-1080p30", "uhd-2160p30", "vertical-1080x1920", "square-1080"].includes(t.id)));

function recentMenu(e: MouseEvent, r: RecentProject) {
  ui.openContextMenu(e, [
    { id: "open", label: "Abrir", disabled: !r.exists, run: () => void flows.openProjectPath(r.path) },
    { id: "reveal", label: "Mostrar en el Explorador", disabled: !r.exists, run: () => void flows.revealInFolder(r.path) },
    { id: "remove", label: "Quitar de la lista", separatorBefore: true, run: () => void app.removeRecent(r.path) },
  ]);
}

async function quickCreate(id: string) {
  const t = app.templates.find((t) => t.id === id);
  if (t) await flows.createProject("", t.settings);
}
</script>

<template>
  <div class="welcome">
    <div class="inner">
      <section class="start">
        <div class="brand">
          <AstraMark class="mark" />
          <div>
            <h1>Astra Video Editor</h1>
            <p class="muted num">Versión {{ app.capabilities?.appVersion }}</p>
          </div>
        </div>

        <div v-if="app.ffmpegMissing" class="banner danger" role="alert">
          <TriangleAlert :size="18" />
          <div>
            <p class="b-title">No se encontró FFmpeg</p>
            <p class="b-text">Sin FFmpeg no se pueden importar ni analizar medios. {{ app.capabilities?.ffmpegError }}</p>
          </div>
        </div>

        <div v-for="r in app.recoveries" :key="r.projectId" class="banner warn" role="status">
          <History :size="18" />
          <div class="b-body">
            <p class="b-title">Hay cambios sin guardar de «{{ r.projectName }}»</p>
            <p class="b-text">
              Astra se cerró antes de guardarlos. Copia de {{ formatRelative(r.savedAt) }}, {{ r.mediaCount }} medio(s).
            </p>
            <div class="b-actions">
              <button type="button" class="btn primary small" @click="flows.recover(r)">Recuperar</button>
              <button type="button" class="btn ghost small" @click="flows.discardRecovery(r)">Descartar</button>
            </div>
          </div>
        </div>

        <div class="actions">
          <button type="button" class="btn primary large" @click="ui.newProjectOpen = true">
            <Plus />Nuevo proyecto
          </button>
          <button type="button" class="btn large" @click="flows.openProjectDialog()">
            <FolderOpen />Abrir proyecto…
          </button>
        </div>

        <div class="quick">
          <h2>Empezar con un formato</h2>
          <div class="templates">
            <button v-for="t in quickTemplates" :key="t.id" type="button" class="tpl" @click="quickCreate(t.id)">
              <AspectGlyph :width="t.settings.width" :height="t.settings.height" class="tpl-glyph" />
              <span class="tpl-name">{{ t.name }}</span>
              <span class="tpl-spec num faint">{{ t.settings.width }} × {{ t.settings.height }}</span>
              <span class="tpl-spec num faint">{{ formatFps(t.settings.frameRate) }} fps</span>
            </button>
          </div>
        </div>
      </section>

      <section class="recent" aria-labelledby="recent-title">
        <h2 id="recent-title">Recientes</h2>
        <ul v-if="app.recent.length" class="recent-list">
          <li v-for="r in app.recent" :key="r.path">
            <button
              type="button"
              class="recent-item"
              :class="{ missing: !r.exists }"
              :title="r.exists ? r.path : `No se encuentra: ${r.path}`"
              @click="flows.openProjectPath(r.path)"
              @contextmenu="recentMenu($event, r)"
            >
              <span class="r-name truncate">{{ r.name }}</span>
              <span class="r-when faint">{{ r.exists ? formatRelative(r.openedAt) : "No se encuentra" }}</span>
              <span class="r-path truncate faint">{{ r.path }}</span>
            </button>
          </li>
        </ul>
        <div v-else class="empty">
          <p>Los proyectos que abras aparecerán aquí.</p>
          <p class="faint">También puedes arrastrar un archivo .astra a esta ventana.</p>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.welcome {
  height: 100%;
  overflow-y: auto;
  padding: var(--sp-10) var(--sp-8);
  background:
    radial-gradient(1200px 600px at 15% -10%, var(--accent-softer), transparent 60%),
    var(--chrome);
}

.inner {
  display: grid;
  grid-template-columns: minmax(380px, 520px) minmax(320px, 460px);
  justify-content: center;
  align-items: start;
  gap: 72px;
  max-width: 1120px;
  margin: 4vh auto 0;
}

.brand {
  display: flex;
  align-items: center;
  gap: var(--sp-4);
  margin-bottom: var(--sp-8);
}

.mark {
  width: 52px;
  height: 52px;
}

h1 {
  font-size: var(--fs-28);
  font-weight: var(--fw-semibold);
  letter-spacing: -0.02em;
  line-height: var(--lh-tight);
}

h2 {
  margin-bottom: var(--sp-3);
  color: var(--text-2);
  font-size: var(--fs-13);
  font-weight: var(--fw-medium);
}

.actions {
  display: flex;
  gap: var(--sp-2);
  margin-bottom: var(--sp-10);
}

.templates {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: var(--sp-2);
}

.tpl {
  display: grid;
  justify-items: start;
  gap: 2px;
  padding: var(--sp-3);
  border: 1px solid var(--line);
  border-radius: var(--r-panel);
  background: var(--panel);
  text-align: left;
  transition: border-color var(--dur-fast), background var(--dur-fast);
}

.tpl:hover {
  border-color: var(--accent);
  background: var(--panel-2);
}

.tpl-glyph {
  margin-bottom: var(--sp-2);
  color: var(--text-2);
}

.tpl:hover .tpl-glyph {
  color: var(--accent-text);
}

.tpl-name {
  font-weight: var(--fw-medium);
}

.tpl-spec {
  font-size: var(--fs-12);
}

.banner {
  display: flex;
  gap: var(--sp-3);
  margin-bottom: var(--sp-4);
  padding: var(--sp-3) var(--sp-4);
  border-radius: var(--r-panel);
  border: 1px solid var(--line);
}

.banner.warn {
  background: var(--warn-soft);
}

.banner.warn > svg {
  color: var(--warn);
  flex: none;
  margin-top: 1px;
}

.banner.danger {
  background: var(--danger-soft);
}

.banner.danger > svg {
  color: var(--danger);
  flex: none;
  margin-top: 1px;
}

.b-title {
  font-weight: var(--fw-medium);
}

.b-text {
  margin-top: 2px;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.b-actions {
  display: flex;
  gap: var(--sp-2);
  margin-top: var(--sp-3);
}

.recent {
  padding-top: 6px;
}

.recent-list {
  margin: 0;
  padding: 0;
  list-style: none;
  border-top: 1px solid var(--line);
}

.recent-list li {
  border-bottom: 1px solid var(--line);
}

.recent-item {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 2px var(--sp-3);
  width: 100%;
  padding: 10px var(--sp-2);
  border: 0;
  background: transparent;
  text-align: left;
  border-radius: var(--r-control);
}

.recent-item:hover {
  background: var(--hover);
}

.r-name {
  font-weight: var(--fw-medium);
}

.r-when {
  font-size: var(--fs-12);
  text-align: right;
}

.r-path {
  grid-column: 1 / -1;
  font-size: var(--fs-12);
}

.recent-item.missing .r-name {
  color: var(--text-3);
  text-decoration: line-through;
}

.empty {
  display: grid;
  gap: 4px;
  padding: var(--sp-6) 0;
  color: var(--text-2);
  border-top: 1px solid var(--line);
}

@media (max-width: 1100px) {
  .inner {
    grid-template-columns: minmax(0, 560px);
    gap: var(--sp-10);
  }
}
</style>
