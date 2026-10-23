<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { HardDrive, Info, Palette, Save } from "@lucide/vue";
import Modal from "@/components/common/Modal.vue";
import { useApp } from "@/stores/app";
import { useUi } from "@/stores/ui";
import { useDialogs } from "@/stores/dialogs";
import { useNotices } from "@/stores/notices";
import { formatBytes } from "@/lib/format";
import * as flows from "@/lib/workflows";
import { checkForUpdates, type UpdateResult } from "@/lib/updates";
import { openUrl } from "@tauri-apps/plugin-opener";

const emit = defineEmits<{ close: [] }>();
const app = useApp();
const ui = useUi();
const dialogs = useDialogs();
const notices = useNotices();

const ACCENTS = ["#5b8cff", "#8b6cff", "#e0679e", "#ff7a59", "#f2b53d", "#3fbf8f", "#2fb6c7", "#a3a3ab"];
const sections = [
  { id: "appearance", label: "Apariencia", icon: Palette },
  { id: "projects", label: "Proyectos", icon: Save },
  { id: "storage", label: "Almacenamiento", icon: HardDrive },
  { id: "about", label: "Acerca de", icon: Info },
] as const;

const clearing = ref(false);
const s = computed(() => app.settings);
const enc = computed(() => app.capabilities?.encoders ?? null);
const minutes = computed({
  get: () => Math.round(s.value.autosaveIntervalSecs / 60 * 2) / 2,
  set: (v: number) => void app.updateSettings({ autosaveIntervalSecs: Math.round(v * 60) }),
});

onMounted(() => {
  void app.loadCache();
  void app.refreshCapabilities();
});

const checking = ref(false);
const update = ref<UpdateResult | null>(null);
const updateError = ref<string | null>(null);

async function checkUpdates() {
  checking.value = true;
  updateError.value = null;
  try {
    update.value = await checkForUpdates(app.capabilities?.appVersion ?? "0.0.0");
  } catch (e) {
    update.value = null;
    updateError.value = e instanceof Error && e.message.startsWith("GitHub")
      ? e.message
      : "No hay conexión con GitHub. Comprueba tu conexión a internet.";
  } finally {
    checking.value = false;
  }
}

async function clearCache() {
  const ok = await dialogs.ask({
    title: "¿Vaciar la caché?",
    message: "Se borrarán las miniaturas, formas de onda y proxies. Se volverán a generar cuando hagan falta. Tus proyectos y medios no se tocan.",
    buttons: [
      { id: "cancel", label: "Cancelar" },
      { id: "clear", label: "Vaciar caché", kind: "danger" },
    ],
    cancelId: "cancel",
  });
  if (ok !== "clear") return;
  clearing.value = true;
  try {
    await app.clearCache();
    notices.push({ level: "success", title: "Caché vaciada" }, 2500);
  } catch (e) {
    notices.error(e, "No se pudo vaciar la caché");
  } finally {
    clearing.value = false;
  }
}
</script>

<template>
  <Modal title="Preferencias" :width="720" @close="emit('close')">
    <div class="layout">
      <nav class="nav" aria-label="Secciones">
        <button
          v-for="sec in sections"
          :key="sec.id"
          type="button"
          :aria-current="ui.settingsSection === sec.id ? 'page' : undefined"
          @click="ui.settingsSection = sec.id"
        >
          <component :is="sec.icon" :size="15" />{{ sec.label }}
        </button>
      </nav>

      <div class="pane">
        <template v-if="ui.settingsSection === 'appearance'">
          <div class="setting">
            <div>
              <p class="s-title">Tema</p>
              <p class="s-desc">El monitor de previsualización se mantiene oscuro en todos los temas para juzgar bien el color.</p>
            </div>
            <div class="segmented">
              <button type="button" :aria-pressed="s.theme === 'dark'" @click="app.updateSettings({ theme: 'dark' })">Oscuro</button>
              <button type="button" :aria-pressed="s.theme === 'light'" @click="app.updateSettings({ theme: 'light' })">Claro</button>
              <button type="button" :aria-pressed="s.theme === 'system'" @click="app.updateSettings({ theme: 'system' })">Sistema</button>
            </div>
          </div>
          <div class="setting column">
            <p class="s-title">Color de acento</p>
            <div class="swatches" role="radiogroup" aria-label="Color de acento">
              <button
                v-for="c in ACCENTS"
                :key="c"
                type="button"
                role="radio"
                class="swatch"
                :aria-checked="s.accentColor.toLowerCase() === c"
                :aria-label="c"
                :style="{ background: c }"
                @click="app.updateSettings({ accentColor: c })"
              />
              <label class="custom" title="Color personalizado">
                <input type="color" :value="s.accentColor" aria-label="Color personalizado" @change="app.updateSettings({ accentColor: ($event.target as HTMLInputElement).value })" />
                <span class="num">{{ s.accentColor }}</span>
              </label>
            </div>
          </div>
          <label class="setting">
            <div>
              <p class="s-title">Reducir animaciones</p>
              <p class="s-desc">Desactiva transiciones y movimientos de la interfaz.</p>
            </div>
            <input type="checkbox" class="switch" :checked="s.reduceMotion" @change="app.updateSettings({ reduceMotion: ($event.target as HTMLInputElement).checked })" />
          </label>
        </template>

        <template v-else-if="ui.settingsSection === 'projects'">
          <label class="setting">
            <div>
              <p class="s-title">Autoguardado</p>
              <p class="s-desc">Guarda una copia de recuperación de los cambios sin guardar. Nunca sobrescribe tu archivo; si Astra se cierra de forma inesperada, podrás recuperar el trabajo al volver a abrirla.</p>
            </div>
            <input type="checkbox" class="switch" :checked="s.autosaveEnabled" @change="app.updateSettings({ autosaveEnabled: ($event.target as HTMLInputElement).checked })" />
          </label>
          <div class="setting" :class="{ off: !s.autosaveEnabled }">
            <div>
              <p class="s-title">Frecuencia</p>
              <p class="s-desc">Cada cuánto se escribe la copia de recuperación.</p>
            </div>
            <select v-model.number="minutes" class="select interval" :disabled="!s.autosaveEnabled">
              <option :value="0.5">Cada 30 segundos</option>
              <option :value="1">Cada minuto</option>
              <option :value="2">Cada 2 minutos</option>
              <option :value="5">Cada 5 minutos</option>
              <option :value="10">Cada 10 minutos</option>
            </select>
          </div>
          <label class="setting">
            <div>
              <p class="s-title">Crear proxies automáticamente</p>
              <p class="s-desc">Genera copias ligeras de los formatos que la vista previa no reproduce (ProRes, AVI, HEVC sin soporte…). La exportación siempre usa los originales.</p>
            </div>
            <input type="checkbox" class="switch" :checked="s.autoProxy" @change="app.updateSettings({ autoProxy: ($event.target as HTMLInputElement).checked })" />
          </label>
        </template>

        <template v-else-if="ui.settingsSection === 'storage'">
          <div class="setting">
            <div>
              <p class="s-title">Caché de medios</p>
              <p class="s-desc">Miniaturas, formas de onda y proxies. Se puede vaciar sin perder nada.</p>
              <button v-if="app.cache" type="button" class="link" @click="flows.revealInFolder(app.cache.path)">{{ app.cache.path }}</button>
            </div>
            <div class="cache">
              <span class="num">{{ app.cache ? formatBytes(app.cache.bytes) : "…" }}</span>
              <button type="button" class="btn small" :disabled="clearing" @click="clearCache">{{ clearing ? "Vaciando…" : "Vaciar" }}</button>
            </div>
          </div>
          <div class="setting">
            <div>
              <p class="s-title">Copias de recuperación y registros</p>
              <p class="s-desc">Astra no envía datos ni medios a ningún servidor. Todo se procesa en este equipo.</p>
              <button v-if="app.capabilities" type="button" class="link" @click="flows.revealInFolder(app.capabilities.dataDir)">{{ app.capabilities.dataDir }}</button>
            </div>
          </div>
        </template>

        <template v-else>
          <div class="about">
            <p class="s-title">Astra Video Editor {{ app.capabilities?.appVersion }}</p>
            <dl>
              <dt>FFmpeg</dt>
              <dd>{{ app.capabilities?.ffmpegVersion ?? app.capabilities?.ffmpegError ?? "—" }}</dd>
              <dt>Proxies</dt>
              <dd>
                <template v-if="!enc">Detectando codificadores…</template>
                <template v-else-if="enc.proxy">{{ enc.proxy.name }} {{ enc.proxy.hardware ? "(hardware)" : "(software)" }}</template>
                <template v-else>Sin codificador H.264 ni VP9 disponible</template>
              </dd>
              <dt>Aceleración por hardware</dt>
              <dd>
                <template v-if="!enc">Detectando…</template>
                <template v-else-if="enc.workingHardware.length">{{ enc.workingHardware.join(", ") }}</template>
                <template v-else>No disponible en este equipo</template>
              </dd>
            </dl>
            <div class="updates">
              <button type="button" class="btn" :disabled="checking" @click="checkUpdates">
                {{ checking ? "Buscando…" : "Buscar actualizaciones" }}
              </button>
              <p class="s-desc" role="status">
                <template v-if="updateError">{{ updateError }}</template>
                <template v-else-if="update?.kind === 'upToDate'">Tienes la última versión ({{ update.current }}).</template>
                <template v-else-if="update?.kind === 'noReleases'">Todavía no hay versiones publicadas.</template>
                <template v-else-if="update?.kind === 'available'">
                  Hay una versión nueva: {{ update.latest }}.
                  <button type="button" class="link" @click="openUrl(update.url)">Descargarla</button>
                </template>
                <template v-else>Astra solo se conecta a internet cuando pulsas este botón.</template>
              </p>
            </div>
            <p class="s-desc legal">Astra usa FFmpeg bajo licencia LGPL 2.1. Consulta docs/LICENSES.md para ver todas las licencias de terceros.</p>
          </div>
        </template>
      </div>
    </div>
  </Modal>
</template>

<style scoped>
.layout {
  display: grid;
  grid-template-columns: 170px 1fr;
  gap: 20px;
  min-height: 340px;
}

.nav {
  display: grid;
  align-content: start;
  gap: 2px;
}

.nav button {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 30px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--r-control);
  background: transparent;
  color: var(--text-2);
  text-align: left;
}

.nav button:hover {
  background: var(--hover);
  color: var(--text);
}

.nav button[aria-current="page"] {
  background: var(--active);
  color: var(--text);
}

.nav button[aria-current="page"] svg {
  color: var(--accent-text);
}

.pane {
  display: grid;
  align-content: start;
}

.setting {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 14px 0;
  border-bottom: 1px solid var(--line);
}

.setting.column {
  display: grid;
  gap: 10px;
}

.setting.off {
  opacity: 0.5;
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

.swatches {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.swatch {
  width: 24px;
  height: 24px;
  border: 0;
  border-radius: 50%;
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.2);
}

.swatch[aria-checked="true"] {
  box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--text);
}

.custom {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-left: 6px;
  color: var(--text-2);
  font-size: var(--fs-12);
}

.custom input {
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  background: none;
}

.interval {
  width: 190px;
}

.cache {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: none;
}

.link {
  margin-top: 6px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--accent-text);
  font-size: var(--fs-11);
  text-align: left;
  word-break: break-all;
}

.link:hover {
  text-decoration: underline;
}

.about dl {
  display: grid;
  grid-template-columns: 180px 1fr;
  gap: 8px 16px;
  margin: 16px 0;
  font-size: var(--fs-12);
}

.about dt {
  color: var(--text-3);
}

.about dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.legal {
  margin-top: 8px;
}

.updates {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
}

.updates .s-desc {
  margin: 0;
}

.link {
  padding: 0;
  border: 0;
  background: none;
  color: var(--accent);
  text-decoration: underline;
  cursor: pointer;
}
</style>
