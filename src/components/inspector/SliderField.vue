<script setup lang="ts">
import { computed, ref } from "vue";
import { RotateCcw } from "@lucide/vue";

// Control deslizante con valor editable. Mientras se arrastra emite `preview`
// (la vista previa se actualiza al instante) y al soltar emite `commit` (un
// único paso de deshacer). Doble clic en el nombre o el botón restablecen.

const props = withDefaults(
  defineProps<{
    label: string;
    modelValue: number;
    min: number;
    max: number;
    step?: number;
    /** Valor neutro (para restablecer). */
    neutral?: number;
    /** Valor mostrado ↔ valor real. */
    toDisplay?: (v: number) => number;
    fromDisplay?: (v: number) => number;
    unit?: string;
    decimals?: number;
    disabled?: boolean;
  }>(),
  { step: 0.01, neutral: undefined, toDisplay: (v: number) => v, fromDisplay: (v: number) => v, unit: "", decimals: 0, disabled: false },
);
const emit = defineEmits<{ preview: [value: number]; commit: [value: number] }>();

const dragging = ref<number | null>(null);
const shown = computed(() => dragging.value ?? props.modelValue);
const display = computed(() => {
  const v = props.toDisplay(shown.value);
  return `${v.toLocaleString("es-ES", { minimumFractionDigits: props.decimals, maximumFractionDigits: props.decimals })}${props.unit}`;
});
const changed = computed(() => props.neutral != null && Math.abs(props.modelValue - props.neutral) > 1e-9);

function onInput(e: Event) {
  const v = Number((e.target as HTMLInputElement).value);
  dragging.value = v;
  emit("preview", v);
}

function onChange(e: Event) {
  const v = Number((e.target as HTMLInputElement).value);
  dragging.value = null;
  emit("commit", v);
}

function onType(e: KeyboardEvent) {
  const input = e.target as HTMLInputElement;
  if (e.key === "Escape") {
    input.value = display.value;
    input.blur();
    return;
  }
  if (e.key !== "Enter") return;
  const raw = input.value.replace(",", ".").replace("−", "-").replace(/[^\d.+-]/g, "");
  const n = Number(raw);
  if (raw && Number.isFinite(n)) {
    const v = Math.min(props.max, Math.max(props.min, props.fromDisplay(n)));
    emit("commit", v);
  }
  input.blur();
}

function reset() {
  if (props.neutral != null) emit("commit", props.neutral);
}
</script>

<template>
  <div class="slider-field" :class="{ disabled, keyed: !!$slots.key }">
    <span class="label" :title="neutral != null ? 'Doble clic para restablecer' : undefined" @dblclick="reset">{{ label }}</span>
    <input
      type="range"
      :min="min"
      :max="max"
      :step="step"
      :value="shown"
      :disabled="disabled"
      :aria-label="label"
      @input="onInput"
      @change="onChange"
    />
    <input
      :key="display"
      class="value num"
      :value="display"
      :disabled="disabled"
      :aria-label="`${label} (escribe un valor y pulsa Intro)`"
      @keydown="onType"
      @focus="($event.target as HTMLInputElement).select()"
    />
    <button v-if="neutral != null" type="button" class="reset" :class="{ on: changed }" :disabled="!changed || disabled" :title="`Restablecer ${label.toLowerCase()}`" :aria-label="`Restablecer ${label}`" @click="reset">
      <RotateCcw :size="12" />
    </button>
    <span v-else-if="$slots.key" />
    <span v-if="$slots.key" class="key-slot"><slot name="key" /></span>
  </div>
</template>

<style scoped>
.slider-field {
  display: grid;
  grid-template-columns: 84px minmax(0, 1fr) 58px 18px;
  align-items: center;
  gap: 8px;
  min-height: 26px;
  font-size: var(--fs-12);
}

.slider-field.keyed {
  grid-template-columns: 84px minmax(0, 1fr) 58px 18px 20px;
}

.key-slot {
  display: grid;
  place-items: center;
}

.slider-field.disabled {
  opacity: 0.45;
}

.label {
  color: var(--text-2);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  user-select: none;
}

input[type="range"] {
  width: 100%;
  min-width: 0;
  accent-color: var(--accent);
}

.value {
  width: 100%;
  height: 22px;
  padding: 0 6px;
  border: 0;
  border-radius: 5px;
  background: var(--field);
  color: var(--text);
  font-size: var(--fs-11);
  text-align: right;
  box-shadow: inset 0 0 0 1px var(--line);
}

.value:focus {
  outline: none;
  box-shadow: inset 0 0 0 1.5px var(--accent);
}

.reset {
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: none;
  color: var(--text-3);
  opacity: 0;
}

.reset.on {
  opacity: 1;
}

.reset:hover:not(:disabled) {
  color: var(--accent);
  background: var(--hover);
}
</style>
