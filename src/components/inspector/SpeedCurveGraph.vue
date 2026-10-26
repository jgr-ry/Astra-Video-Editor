<script setup lang="ts">
import { computed } from "vue";
import { curveShape } from "@/lib/speed";
import type { SpeedCurve } from "@/lib/types";

// Dibujo de una curva de velocidad: la línea es la velocidad (escala logarítmica,
// la media en el centro) y, si se da, `at` marca el cabezal (0–1).
const props = withDefaults(defineProps<{ curve: SpeedCurve; at?: number | null; height?: number; width?: number }>(), { at: null, height: 22, width: 48 });

const pad = 2;
const path = computed(() => {
  const pts = curveShape(props.curve, 64);
  // ±3 octavas alrededor de la media ocupan todo el alto.
  const y = (v: number) => {
    const t = Math.min(1, Math.max(-1, Math.log2(v) / 3));
    return pad + ((1 - t) / 2) * (props.height - 2 * pad);
  };
  const x = (u: number) => pad + u * (props.width - 2 * pad);
  const line = pts.map(([u, v], i) => `${i ? "L" : "M"}${x(u).toFixed(2)},${y(v).toFixed(2)}`).join(" ");
  const area = `${line} L${x(1).toFixed(2)},${props.height} L${x(0).toFixed(2)},${props.height} Z`;
  return { line, area, mid: y(1) };
});
const marker = computed(() => (props.at == null ? null : pad + Math.min(1, Math.max(0, props.at)) * (props.width - 2 * pad)));
</script>

<template>
  <svg class="graph" :viewBox="`0 0 ${width} ${height}`" :width="width" :height="height" aria-hidden="true">
    <line class="mid" :x1="0" :x2="width" :y1="path.mid" :y2="path.mid" />
    <path class="area" :d="path.area" />
    <path class="line" :d="path.line" />
    <line v-if="marker != null" class="at" :x1="marker" :x2="marker" y1="0" :y2="height" />
  </svg>
</template>

<style scoped>
.graph {
  display: block;
  overflow: visible;
}

.mid {
  stroke: var(--line);
  stroke-dasharray: 2 2;
  stroke-width: 1;
}

.area {
  fill: color-mix(in srgb, var(--accent) 16%, transparent);
}

.line {
  fill: none;
  stroke: var(--accent);
  stroke-width: 1.5;
  stroke-linejoin: round;
}

.at {
  stroke: var(--text);
  stroke-width: 1;
}
</style>
