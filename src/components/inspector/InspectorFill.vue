<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ArrowLeftRight } from "@lucide/vue";
import type { Clip, Fill, FillKind } from "@/lib/types";
import { fillCss } from "@/lib/look";
import { fillOf } from "@/lib/timeline";
import { useTimeline } from "@/stores/timeline";
import SliderField from "./SliderField.vue";

const props = defineProps<{ clip: Clip }>();
const tl = useTimeline();

const fill = computed(() => fillOf(props.clip)!);
// Ángulo mientras se arrastra (la muestra se actualiza al instante; al soltar, un paso de deshacer).
const draftAngle = ref<number | null>(null);
watch(
  () => props.clip.id,
  () => (draftAngle.value = null),
);
const shown = computed<Fill>(() => ({ ...fill.value, angle: draftAngle.value ?? fill.value.angle }));

const KINDS: Array<{ id: FillKind; label: string }> = [
  { id: "solid", label: "Color" },
  { id: "linear", label: "Lineal" },
  { id: "radial", label: "Radial" },
];

async function update(patch: Partial<Fill>) {
  await tl.edit({ op: "updateFill", clipId: props.clip.id, patch }, { select: false });
}
function commitAngle(v: number) {
  draftAngle.value = null;
  void update({ angle: Math.round(v) });
}
</script>

<template>
  <div class="fill-panel">
    <section class="group">
      <h3>Fondo</h3>
      <div class="sample" :style="{ background: fillCss(shown) }" aria-hidden="true" />
      <div class="row">
        <span class="row-label">Tipo</span>
        <div class="segmented kinds" role="radiogroup" aria-label="Tipo de fondo">
          <button
            v-for="k in KINDS"
            :key="k.id"
            type="button"
            role="radio"
            :aria-checked="fill.kind === k.id"
            :aria-pressed="fill.kind === k.id"
            @click="fill.kind !== k.id && update({ kind: k.id })"
          >
            {{ k.label }}
          </button>
        </div>
      </div>
      <div class="row">
        <span class="row-label">{{ fill.kind === "solid" ? "Color" : "Colores" }}</span>
        <div class="inline">
          <input type="color" class="swatch" :value="fill.color" title="Primer color" aria-label="Primer color" @change="update({ color: ($event.target as HTMLInputElement).value })" />
          <template v-if="fill.kind !== 'solid'">
            <button
              type="button"
              class="icon-btn"
              title="Intercambiar colores"
              aria-label="Intercambiar colores"
              @click="update({ color: fill.color2, color2: fill.color })"
            >
              <ArrowLeftRight />
            </button>
            <input type="color" class="swatch" :value="fill.color2" title="Segundo color" aria-label="Segundo color" @change="update({ color2: ($event.target as HTMLInputElement).value })" />
          </template>
        </div>
      </div>
      <SliderField
        v-if="fill.kind === 'linear'"
        label="Ángulo"
        :model-value="fill.angle"
        :min="0"
        :max="360"
        :step="1"
        :neutral="180"
        unit="°"
        @preview="(v) => (draftAngle = v)"
        @commit="commitAngle"
      />
    </section>
  </div>
</template>

<style scoped>
.group {
  display: grid;
  gap: 8px;
  padding: 12px 14px;
  border-top: 1px solid var(--line);
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.sample {
  height: 54px;
  border: 1px solid var(--line);
  border-radius: 6px;
}

.row {
  display: grid;
  grid-template-columns: 84px minmax(0, 1fr);
  align-items: center;
  gap: 8px;
  font-size: var(--fs-12);
}

.row-label {
  color: var(--text-2);
}

.kinds {
  display: flex;
}

.kinds button {
  flex: 1;
}

.inline {
  display: flex;
  align-items: center;
  gap: 6px;
}

.swatch {
  width: 26px;
  height: 22px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: none;
  cursor: pointer;
}
</style>
