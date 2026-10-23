<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { Activity, CircleCheck, CircleX, LoaderCircle, X } from "@lucide/vue";
import { useJobs } from "@/stores/jobs";

const jobs = useJobs();
const open = ref(false);
const root = ref<HTMLElement | null>(null);

const busy = computed(() => jobs.active.length > 0);
const ringOffset = computed(() => {
  const p = jobs.overallProgress;
  return p == null ? 0 : 50.27 * (1 - p);
});

function toggle() {
  open.value = !open.value;
  if (open.value) window.addEventListener("pointerdown", outside, true);
  else window.removeEventListener("pointerdown", outside, true);
}

function outside(e: PointerEvent) {
  if (root.value && !root.value.contains(e.target as Node)) {
    open.value = false;
    window.removeEventListener("pointerdown", outside, true);
  }
}

onBeforeUnmount(() => window.removeEventListener("pointerdown", outside, true));

const pct = (p: number | null) => (p == null ? "" : `${Math.round(p * 100)} %`);
</script>

<template>
  <div ref="root" class="jobs">
    <button
      type="button"
      class="icon-btn trigger"
      :class="{ busy }"
      :aria-label="busy ? `${jobs.active.length} tareas en curso` : 'Actividad'"
      :title="busy ? `${jobs.active.length} tareas en curso` : 'Actividad'"
      :aria-expanded="open"
      @click="toggle"
    >
      <svg v-if="busy" class="ring" viewBox="0 0 20 20" aria-hidden="true">
        <circle cx="10" cy="10" r="8" class="track" />
        <circle
          cx="10"
          cy="10"
          r="8"
          class="value"
          :class="{ indeterminate: jobs.overallProgress == null }"
          :style="{ strokeDashoffset: jobs.overallProgress == null ? 37 : ringOffset }"
        />
      </svg>
      <Activity v-else />
    </button>

    <div v-if="open" class="popover" role="dialog" aria-label="Actividad">
      <header>
        <h3>Actividad</h3>
        <button v-if="jobs.history.length" type="button" class="btn ghost small" @click="jobs.clearHistory()">Limpiar</button>
      </header>
      <ul v-if="jobs.visible.length || jobs.history.length" class="list">
        <li v-for="j in jobs.visible" :key="j.id" class="job">
          <LoaderCircle class="spin state" :size="15" />
          <div class="body">
            <div class="row">
              <span class="truncate">{{ j.label }}</span>
              <span class="num faint">{{ pct(j.progress) }}</span>
            </div>
            <div class="bar" :class="{ indeterminate: j.progress == null }">
              <div :style="{ width: `${(j.progress ?? 0) * 100}%` }" />
            </div>
            <p v-if="j.message" class="msg truncate faint">{{ j.message }}</p>
          </div>
          <button type="button" class="icon-btn" aria-label="Cancelar" title="Cancelar" @click="jobs.cancel(j.id)">
            <X />
          </button>
        </li>
        <li v-for="j in jobs.history" :key="j.id" class="job done">
          <CircleCheck v-if="j.state === 'succeeded'" class="state ok" :size="15" />
          <CircleX v-else class="state" :class="j.state === 'failed' ? 'bad' : 'faint'" :size="15" />
          <div class="body">
            <span class="truncate">{{ j.label }}</span>
            <p class="msg faint">
              {{ j.state === "succeeded" ? "Terminado" : j.state === "cancelled" ? "Cancelado" : j.error?.message ?? "Falló" }}
            </p>
          </div>
        </li>
      </ul>
      <p v-else class="empty faint">No hay tareas en curso.</p>
      <p v-if="jobs.backgroundCount" class="bg faint num">
        Generando {{ jobs.backgroundCount }} miniatura(s) y forma(s) de onda…
      </p>
    </div>
  </div>
</template>

<style scoped>
.jobs {
  position: relative;
}

.ring {
  width: 18px;
  height: 18px;
  transform: rotate(-90deg);
}

.ring circle {
  fill: none;
  stroke-width: 2.2;
}

.ring .track {
  stroke: var(--line-strong);
}

.ring .value {
  stroke: var(--accent);
  stroke-dasharray: 50.27;
  stroke-linecap: round;
  transition: stroke-dashoffset 300ms;
}

.ring .value.indeterminate {
  animation: spin 1s linear infinite;
  transform-origin: center;
}

.popover {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 70;
  width: 340px;
  padding: var(--sp-2);
  border-radius: var(--r-panel);
  background: var(--raised);
  box-shadow: var(--shadow-pop);
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 4px 6px 8px;
}

h3 {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}

.list {
  max-height: 360px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.job {
  display: grid;
  grid-template-columns: 18px 1fr auto;
  align-items: start;
  gap: 8px;
  padding: 8px 6px;
  border-radius: var(--r-control);
}

.job + .job {
  border-top: 1px solid var(--line);
}

.state {
  margin-top: 2px;
}

.ok {
  color: var(--ok);
}

.bad {
  color: var(--danger);
}

.body {
  min-width: 0;
  display: grid;
  gap: 4px;
}

.row {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}

.msg {
  font-size: var(--fs-11);
}

.bar {
  height: 3px;
  border-radius: 2px;
  background: var(--line-strong);
  overflow: hidden;
}

.bar > div {
  height: 100%;
  background: var(--accent);
  transition: width 200ms;
}

.bar.indeterminate > div {
  width: 30% !important;
  animation: slide 1.2s ease-in-out infinite;
}

.empty,
.bg {
  padding: 10px 6px;
  font-size: var(--fs-12);
}

.spin {
  animation: spin 0.9s linear infinite;
  color: var(--accent);
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes slide {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(340%);
  }
}
</style>
