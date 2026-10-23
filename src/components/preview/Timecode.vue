<script setup lang="ts">
import { computed } from "vue";
import { frameAt, frameToParts } from "@/lib/timecode";
import type { Rational } from "@/lib/types";

// Código de tiempo grande: horas, minutos y segundos en primer plano; los
// fotogramas, más tenues, porque cambian demasiado rápido para leerlos.
const props = defineProps<{ seconds: number; rate: Rational; label?: string }>();
const parts = computed(() => frameToParts(frameAt(props.seconds, props.rate), props.rate));
</script>

<template>
  <span class="tc num" :aria-label="label ?? 'Código de tiempo'" role="timer">
    <span>{{ parts.hours }}</span><span class="sep">:</span><span>{{ parts.minutes }}</span><span class="sep">:</span><span>{{ parts.seconds }}</span><span class="sep f">:</span><span class="frames">{{ parts.frames }}</span>
  </span>
</template>

<style scoped>
.tc {
  display: inline-flex;
  align-items: baseline;
  font-size: var(--fs-20);
  font-weight: var(--fw-medium);
  letter-spacing: 0.01em;
  color: var(--text);
  font-feature-settings: "tnum", "zero";
}

.sep {
  margin: 0 1px;
  color: var(--text-3);
}

.frames,
.sep.f {
  color: var(--text-2);
}
</style>
