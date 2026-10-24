<script setup lang="ts">
import { computed, ref } from "vue";
import { AudioLines, Eye, EyeOff, Film, Lock, LockOpen, Volume2, VolumeX } from "@lucide/vue";
import type { Track } from "@/lib/types";
import InlineRename from "@/components/library/InlineRename.vue";

const props = defineProps<{ track: Track; height: number }>();
const emit = defineEmits<{
  update: [patch: { name?: string; locked?: boolean; hidden?: boolean; muted?: boolean; solo?: boolean }];
  menu: [e: MouseEvent];
}>();

const renaming = ref(false);
const gainLabel = computed(() => {
  const v = props.track.volume ?? 1;
  if (v <= 0) return "−∞";
  const db = Math.round(20 * Math.log10(v));
  return `${db > 0 ? "+" : db < 0 ? "−" : ""}${Math.abs(db)} dB`;
});

function commit(name: string) {
  renaming.value = false;
  emit("update", { name });
}
</script>

<template>
  <div
    class="header"
    :class="[track.kind, { locked: track.locked, compact: height < 48 }]"
    :style="{ height: `${height}px` }"
    @contextmenu="emit('menu', $event)"
    @dblclick="renaming = true"
  >
    <component :is="track.kind === 'video' ? Film : AudioLines" :size="13" class="kind" />
    <InlineRename v-if="renaming" :value="track.name" label="Nombre de la pista" @commit="commit" @cancel="renaming = false" />
    <span v-else class="name truncate" :title="`${track.name} (doble clic para renombrar)`">{{ track.name }}</span>
    <span v-if="(track.volume ?? 1) !== 1" class="gain num" :title="'Volumen de la pista (clic derecho para cambiarlo)'">{{ gainLabel }}</span>
    <div class="buttons">
      <button
        v-if="track.kind === 'video'"
        type="button"
        class="tb"
        :aria-pressed="track.hidden"
        :title="track.hidden ? 'Mostrar pista' : 'Ocultar pista'"
        :aria-label="track.hidden ? 'Mostrar pista' : 'Ocultar pista'"
        @click.stop="emit('update', { hidden: !track.hidden })"
      >
        <EyeOff v-if="track.hidden" :size="13" />
        <Eye v-else :size="13" />
      </button>
      <button
        type="button"
        class="tb"
        :aria-pressed="track.muted"
        :title="track.muted ? 'Activar sonido' : 'Silenciar pista'"
        :aria-label="track.muted ? 'Activar sonido' : 'Silenciar pista'"
        @click.stop="emit('update', { muted: !track.muted })"
      >
        <VolumeX v-if="track.muted" :size="13" />
        <Volume2 v-else :size="13" />
      </button>
      <button
        type="button"
        class="tb solo"
        :aria-pressed="!!track.solo"
        :title="track.solo ? 'Quitar el solo' : 'Solo: escuchar solo esta pista'"
        :aria-label="track.solo ? 'Quitar el solo' : 'Solo de la pista'"
        @click.stop="emit('update', { solo: !track.solo })"
      >
        S
      </button>
      <button
        type="button"
        class="tb"
        :aria-pressed="track.locked"
        :title="track.locked ? 'Desbloquear pista' : 'Bloquear pista'"
        :aria-label="track.locked ? 'Desbloquear pista' : 'Bloquear pista'"
        @click.stop="emit('update', { locked: !track.locked })"
      >
        <Lock v-if="track.locked" :size="13" />
        <LockOpen v-else :size="13" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.header {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 6px 0 10px;
  border-bottom: 1px solid var(--line);
  background: var(--panel);
  font-size: var(--fs-12);
  color: var(--text-2);
}

.header.compact {
  gap: 4px;
}

.kind {
  flex: none;
  color: var(--text-3);
}

.header.video .kind {
  color: color-mix(in oklab, var(--accent) 70%, var(--text-2));
}

.header.audio .kind {
  color: #4fbf94;
}

.name {
  flex: 1;
  min-width: 0;
  color: var(--text);
}

.buttons {
  display: flex;
  gap: 1px;
  flex: none;
}

.tb {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--text-3);
}

.tb:hover {
  background: var(--hover);
  color: var(--text);
}

.tb[aria-pressed="true"] {
  color: var(--warn);
}

.tb.solo {
  font-size: 11px;
  font-weight: var(--fw-semibold);
}

.tb.solo[aria-pressed="true"] {
  background: color-mix(in oklab, var(--warn) 22%, transparent);
}

.gain {
  flex: none;
  color: var(--text-3);
  font-size: var(--fs-11);
}

.header.locked {
  background: repeating-linear-gradient(135deg, var(--panel) 0 6px, var(--panel-2) 6px 12px);
}
</style>
