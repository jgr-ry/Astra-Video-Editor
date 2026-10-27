<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { wheelJoin, wheelSplit, type Rgb } from "@/lib/colorWheel";

// Rueda de color de etalonaje: el punto desplaza el color (hacia el tono al que
// apunta) y la barra de abajo sube o baja el nivel de los tres canales a la vez.
// Trabaja con los valores por canal [R, G, B] del núcleo: el nivel es su media y el
// desplazamiento de color, lo que cada canal se aparta de ella.

const props = defineProps<{
  label: string;
  modelValue: Rgb;
  /** Valor neutro de cada canal (0 para la elevación, 1 para gamma y ganancia). */
  neutral: number;
  /** Desplazamiento de color máximo (borde de la rueda) y alcance de la barra. */
  range: number;
  levelRange: number;
  /** Gamma: se trabaja en escala logarítmica (doble y mitad son simétricos). */
  log?: boolean;
}>();
const emit = defineEmits<{ preview: [Rgb]; commit: [Rgb] }>();

const scale = computed(() => ({ neutral: props.neutral, range: props.range, log: props.log }));
const split = (v: Rgb) => wheelSplit(v, scale.value);
const join = (level: number, x: number, y: number) => wheelJoin(level, x, y, scale.value);
const base = computed(() => (props.log ? Math.log2(props.neutral) : props.neutral));

const state = computed(() => split(props.modelValue));
const live = ref<{ level: number; x: number; y: number } | null>(null);
const shown = computed(() => live.value ?? state.value);
const puck = computed(() => ({ left: `${50 + shown.value.x * 50}%`, top: `${50 + shown.value.y * 50}%` }));
const neutralNow = computed(() => Math.abs(shown.value.x) < 1e-4 && Math.abs(shown.value.y) < 1e-4 && Math.abs(shown.value.level) < 1e-4);

const wheel = ref<HTMLElement | null>(null);
function pointAt(e: PointerEvent) {
  const r = wheel.value!.getBoundingClientRect();
  return { x: ((e.clientX - r.left) / r.width) * 2 - 1, y: ((e.clientY - r.top) / r.height) * 2 - 1 };
}
// El punto se arrastra de forma relativa (no salta al sitio del clic); con Mayús, a un
// cuarto de la velocidad. Un clic sin mover no cambia nada.
let drag: { p0: { x: number; y: number }; s0: { level: number; x: number; y: number }; fine: number; moved: boolean } | null = null;
function down(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  drag = { p0: pointAt(e), s0: { ...shown.value }, fine: e.shiftKey ? 0.25 : 1, moved: false };
}
function move(e: PointerEvent) {
  if (!drag) return;
  const p = pointAt(e);
  const fine = e.shiftKey ? 0.25 : 1;
  if (fine !== drag.fine) {
    // Al pulsar o soltar Mayús a mitad, se sigue desde donde está el punto.
    drag = { ...drag, p0: p, s0: { ...shown.value }, fine };
  }
  if (Math.hypot(p.x - drag.p0.x, p.y - drag.p0.y) > 0.01) drag.moved = true;
  if (!drag.moved) return;
  let x = drag.s0.x + (p.x - drag.p0.x) * fine;
  let y = drag.s0.y + (p.y - drag.p0.y) * fine;
  const r = Math.hypot(x, y);
  if (r > 1) {
    x /= r;
    y /= r;
  }
  live.value = { level: drag.s0.level, x, y };
  emit("preview", join(drag.s0.level, x, y));
}
function up() {
  if (!drag) return;
  const moved = drag.moved;
  drag = null;
  if (moved && live.value) emit("commit", join(live.value.level, live.value.x, live.value.y));
  else live.value = null;
}
// Cuando llega el valor confirmado, deja de mostrarse el provisional.
watch(
  () => props.modelValue,
  () => {
    if (!drag) live.value = null;
  },
);
function onLevel(e: Event, done: boolean) {
  const level = Number((e.target as HTMLInputElement).value);
  const s = shown.value;
  const v = join(level, s.x, s.y);
  if (done) {
    live.value = null;
    emit("commit", v);
  } else {
    live.value = { level, x: s.x, y: s.y };
    emit("preview", v);
  }
}
function reset() {
  live.value = null;
  emit("commit", [props.neutral, props.neutral, props.neutral]);
}
function nudge(e: KeyboardEvent) {
  const step = e.shiftKey ? 0.1 : 0.02;
  const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
  if (!d) return;
  e.preventDefault();
  // Desde lo que se ve (con la flecha pulsada, el núcleo aún no ha respondido).
  const s = shown.value;
  let [x, y] = [s.x + d[0]!, s.y + d[1]!];
  const r = Math.hypot(x, y);
  if (r > 1) [x, y] = [x / r, y / r];
  live.value = { level: s.level, x, y };
  emit("commit", join(s.level, x, y));
}
const levelText = computed(() => {
  const v = props.log ? 2 ** (base.value + shown.value.level) : props.neutral + shown.value.level;
  return (props.log ? v.toFixed(2) : (v >= 0 && props.neutral === 0 ? "+" : "") + v.toFixed(2)).replace(".", ",");
});
</script>

<template>
  <div class="cw">
    <div
      ref="wheel"
      class="wheel"
      role="slider"
      tabindex="0"
      :aria-label="`${label}: color`"
      :aria-valuetext="neutralNow ? 'neutro' : 'desplazado'"
      @pointerdown="down"
      @pointermove="move"
      @pointerup="up"
      @pointercancel="up"
      @dblclick="reset"
      @keydown="nudge"
    >
      <span class="ring" />
      <span class="cross" />
      <span class="puck" :style="puck" />
    </div>
    <div class="name">
      <span>{{ label }}</span>
      <span class="num faint">{{ levelText }}</span>
    </div>
    <input
      class="level"
      type="range"
      :min="-levelRange"
      :max="levelRange"
      :step="levelRange / 100"
      :value="shown.level"
      :aria-label="`${label}: nivel`"
      @input="onLevel($event, false)"
      @change="onLevel($event, true)"
      @dblclick="reset"
    />
  </div>
</template>

<style scoped>
.cw {
  display: grid;
  gap: 4px;
  min-width: 0;
}

.wheel {
  position: relative;
  width: 100%;
  aspect-ratio: 1;
  border-radius: 50%;
  background: conic-gradient(from 0deg, #f33, #ff3, #3f3, #3ff, #33f, #f3f, #f33);
  cursor: crosshair;
  touch-action: none;
  outline: none;
}

.wheel:focus-visible {
  box-shadow: 0 0 0 2px var(--accent);
}

.ring {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: radial-gradient(circle, var(--panel-2) 0%, color-mix(in srgb, var(--panel-2) 70%, transparent) 55%, transparent 100%);
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.35);
}

.cross {
  position: absolute;
  inset: 0;
  background:
    linear-gradient(var(--line), var(--line)) center / 1px 100% no-repeat,
    linear-gradient(var(--line), var(--line)) center / 100% 1px no-repeat;
  opacity: 0.6;
  pointer-events: none;
}

.puck {
  position: absolute;
  width: 10px;
  height: 10px;
  margin: -5px 0 0 -5px;
  border: 2px solid #fff;
  border-radius: 50%;
  background: rgb(0 0 0 / 0.35);
  box-shadow: 0 0 0 1px rgb(0 0 0 / 0.5);
  pointer-events: none;
}

.name {
  display: flex;
  justify-content: space-between;
  gap: 4px;
  font-size: var(--fs-11);
  color: var(--text-2);
}

.level {
  width: 100%;
  accent-color: var(--accent);
}
</style>
