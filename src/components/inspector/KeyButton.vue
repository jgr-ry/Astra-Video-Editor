<script setup lang="ts">
import { computed } from "vue";
import { Diamond } from "@lucide/vue";
import { keyAt, lookOf } from "@/lib/look";
import { findClip } from "@/lib/timeline";
import { useTimeline } from "@/stores/timeline";
import type { KeyProp, Uuid } from "@/lib/types";

// Rombo de fotograma clave junto a una propiedad animable:
// hueco = sin animar; con un punto = animada (pulsar añade una clave aquí);
// relleno = hay una clave en el cabezal (pulsar la quita).

const props = defineProps<{ clipId: Uuid | null; prop: KeyProp; value: number; label: string }>();
const tl = useTimeline();

const state = computed(() => {
  const c = props.clipId ? findClip(tl.timeline, props.clipId)?.clip : null;
  const local = props.clipId ? tl.localFrame(props.clipId) : null;
  if (!c || local == null) return { disabled: true, animated: false, on: false };
  const keys = lookOf(c.look).keyframes[props.prop];
  return { disabled: false, animated: keys.length > 0, on: !!keyAt(keys, local) };
});

const title = computed(() => {
  const s = state.value;
  if (s.disabled) return props.clipId ? "Coloca el cabezal sobre el clip para animar" : "Selecciona un solo clip para animar";
  if (s.on) return `Quitar el fotograma clave de ${props.label.toLowerCase()}`;
  if (s.animated) return `Añadir un fotograma clave de ${props.label.toLowerCase()} en el cabezal`;
  return `Animar ${props.label.toLowerCase()}: añade un fotograma clave en el cabezal`;
});

function toggle() {
  if (props.clipId && !state.value.disabled) void tl.toggleKey(props.clipId, props.prop, props.value);
}
</script>

<template>
  <button
    type="button"
    class="key"
    :class="{ animated: state.animated, on: state.on }"
    :disabled="state.disabled"
    :aria-pressed="state.on"
    :aria-label="title"
    :title="title"
    @click="toggle"
  >
    <Diamond :size="12" />
  </button>
</template>

<style scoped>
.key {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: none;
  color: var(--text-3);
  cursor: pointer;
}

.key:hover:not(:disabled) {
  background: var(--hover);
  color: var(--text);
}

.key:disabled {
  opacity: 0.35;
  cursor: default;
}

.key.animated {
  color: var(--key, #f2b53d);
}

.key.on :deep(svg) {
  fill: currentColor;
}
</style>
