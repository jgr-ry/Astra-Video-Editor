<script setup lang="ts">
import { computed } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { releasePage } from "@/lib/updates";
import { useApp } from "@/stores/app";
import { useUpdates } from "@/stores/updates";

const app = useApp();
const updates = useUpdates();
const s = computed(() => app.settings);
const notes = computed(() => (updates.available?.notes ?? "").split("\n").filter(Boolean).slice(0, 6));
const status = computed(() => {
  if (updates.progress?.kind === "installing") return "Instalando… Astra se cerrará y se volverá a abrir sola.";
  if (updates.progress) return updates.percent == null ? "Preparando la descarga…" : `Descargando… ${updates.percent} %`;
  if (updates.error) return updates.error;
  if (updates.available) return `Hay una versión nueva: ${updates.available.version}.`;
  if (updates.upToDate) return "Tienes la última versión.";
  return "Las versiones nuevas llegan de la página de Astra en GitHub.";
});
const checked = (e: Event) => (e.target as HTMLInputElement).checked;
</script>

<template>
  <div class="setting">
    <div>
      <p class="s-title">Astra Video Editor {{ updates.info?.current ?? app.capabilities?.appVersion }}</p>
      <p class="s-desc" role="status" :class="{ bad: updates.error && !updates.progress }">{{ status }}</p>
      <div v-if="updates.percent != null" class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="updates.percent">
        <span :style="{ transform: `scaleX(${updates.percent / 100})` }" />
      </div>
    </div>
    <template v-if="!updates.progress">
      <button v-if="updates.available && updates.info?.supported" type="button" class="btn primary" @click="updates.install()">Instalar ahora</button>
      <button v-else-if="updates.available" type="button" class="btn primary" @click="openUrl(releasePage(updates.available.version))">Descargar</button>
      <button v-else type="button" class="btn" :disabled="updates.checking" @click="updates.check()">
        {{ updates.checking ? "Buscando…" : "Buscar actualizaciones" }}
      </button>
    </template>
  </div>

  <ul v-if="updates.available && notes.length" class="notes" aria-label="Novedades">
    <li v-for="n in notes" :key="n">{{ n }}</li>
  </ul>

  <label class="setting">
    <div>
      <p class="s-title">Buscar actualizaciones</p>
      <p class="s-desc">Al abrir Astra y cada 6 horas. Es una consulta anónima a GitHub; tus proyectos y medios no salen de este equipo.</p>
    </div>
    <input type="checkbox" class="switch" :checked="s.checkUpdates" @change="app.updateSettings({ checkUpdates: checked($event) })" />
  </label>
  <label v-if="updates.info?.supported" class="setting" :class="{ off: !s.checkUpdates }">
    <div>
      <p class="s-title">Instalar solas</p>
      <p class="s-desc">Se descargan de fondo y se instalan cuando no estás usando el equipo. Nunca con cambios sin guardar ni una exportación en marcha. Después se vuelve a abrir tu proyecto.</p>
    </div>
    <input type="checkbox" class="switch" :disabled="!s.checkUpdates" :checked="s.checkUpdates && s.autoUpdate" @change="app.updateSettings({ autoUpdate: checked($event) })" />
  </label>
  <p v-else-if="updates.info" class="s-desc">Esta copia no se instaló con el instalador .exe, así que las versiones nuevas se descargan desde GitHub.</p>
</template>

<style scoped>
.setting {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 14px 0;
  border-bottom: 1px solid var(--line);
}

.setting.off {
  opacity: 0.5;
}

.setting .btn {
  flex: none;
}

.s-title {
  font-weight: var(--fw-medium);
}

.s-desc {
  margin-top: 2px;
  max-width: 52ch;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.s-desc.bad {
  color: var(--danger, #e5484d);
}

.bar {
  width: 280px;
  height: 5px;
  margin-top: 8px;
  overflow: hidden;
  border-radius: 3px;
  background: var(--active);
}

.bar span {
  display: block;
  height: 100%;
  border-radius: 3px;
  background: var(--accent);
  transform-origin: left;
  transition: transform 140ms linear;
}

.notes {
  margin: 0;
  padding: 12px 0 12px 18px;
  border-bottom: 1px solid var(--line);
  color: var(--text-2);
  font-size: var(--fs-12);
  line-height: 1.5;
}
</style>
