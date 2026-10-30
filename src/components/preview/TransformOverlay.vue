<script setup lang="ts">
import { computed, ref } from "vue";
import { useTimeline } from "@/stores/timeline";
import type { Transform } from "@/lib/types";
import type { LayerView } from "./programTypes";

// Edición directa en el monitor: clic para elegir un clip, arrastrar para
// moverlo, esquinas para escalarlo y el tirador superior para girarlo. Mientras
// se arrastra solo cambia la vista previa; al soltar se aplica un único paso de
// deshacer en el núcleo.

const props = defineProps<{ frame: { width: number; height: number }; layers: LayerView[] }>();
const tl = useTimeline();

const SNAP_PX = 8;

const selected = computed(() => {
  if (tl.playing || tl.selection.length === 0) return null;
  // Con vídeo y audio vinculados seleccionados, la capa visual del grupo.
  return props.layers.find((l) => tl.selection.includes(l.slot.clip.id)) ?? null;
});

const box = computed(() => {
  const l = selected.value;
  if (!l) return null;
  return { cx: l.center[0], cy: l.center[1], w: l.box.width * l.scale * l.stretch[0], h: l.box.height * l.scale * l.stretch[1], rot: l.drawnRotation };
});

type Mode = "move" | "scale" | "rotate";
const drag = ref<{ mode: Mode; x0: number; y0: number; start: Transform; cx: number; cy: number; id: string; values: Partial<Record<"x" | "y" | "scale" | "rotation", number>> } | null>(null);
const guides = ref<{ v: boolean; h: boolean }>({ v: false, h: false });
const root = ref<HTMLElement | null>(null);

function local(e: PointerEvent): [number, number] {
  const r = root.value!.getBoundingClientRect();
  return [e.clientX - r.left, e.clientY - r.top];
}

/** Capa visible bajo el puntero (la de encima). */
function hit(x: number, y: number): LayerView | null {
  const sorted = [...props.layers].sort((a, b) => b.z - a.z);
  for (const l of sorted) {
    if (l.opacity <= 0.02) continue;
    const rad = (-l.drawnRotation * Math.PI) / 180;
    const dx = x - l.center[0];
    const dy = y - l.center[1];
    const lx = dx * Math.cos(rad) - dy * Math.sin(rad);
    const ly = dx * Math.sin(rad) + dy * Math.cos(rad);
    if (Math.abs(lx) <= (l.box.width * l.scale * Math.abs(l.stretch[0])) / 2 && Math.abs(ly) <= (l.box.height * l.scale * Math.abs(l.stretch[1])) / 2) return l;
  }
  return null;
}

function begin(e: PointerEvent, mode: Mode, layer: LayerView) {
  e.preventDefault();
  e.stopPropagation();
  const [x, y] = local(e);
  drag.value = { mode, x0: x, y0: y, start: { ...layer.tf }, cx: layer.center[0], cy: layer.center[1], id: layer.slot.clip.id, values: {} };
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
}

function onDown(e: PointerEvent) {
  if (e.button !== 0) return;
  const [x, y] = local(e);
  const l = hit(x, y);
  if (!l) {
    tl.clearSelection();
    return;
  }
  if (!tl.selection.includes(l.slot.clip.id)) tl.select(l.slot.clip.id);
  begin(e, "move", l);
}

function onMove(e: PointerEvent) {
  const d = drag.value;
  if (!d) return;
  const [x, y] = local(e);
  const { width: fw, height: fh } = props.frame;
  const t: Partial<Transform> = {};
  if (d.mode === "move") {
    let nx = d.start.x + (x - d.x0) / fw;
    let ny = d.start.y + (y - d.y0) / fh;
    // Imán al centro del cuadro (Alt para moverse libremente).
    const snapV = !e.altKey && Math.abs(nx * fw) < SNAP_PX;
    const snapH = !e.altKey && Math.abs(ny * fh) < SNAP_PX;
    if (snapV) nx = 0;
    if (snapH) ny = 0;
    guides.value = { v: snapV, h: snapH };
    t.x = nx;
    t.y = ny;
  } else if (d.mode === "scale") {
    const r0 = Math.hypot(d.x0 - d.cx, d.y0 - d.cy) || 1;
    const r1 = Math.hypot(x - d.cx, y - d.cy);
    let s = d.start.scale * (r1 / r0);
    if (!e.altKey && Math.abs(s - 1) < 0.03) s = 1;
    t.scale = Math.min(10, Math.max(0.05, s));
  } else {
    const a0 = Math.atan2(d.y0 - d.cy, d.x0 - d.cx);
    const a1 = Math.atan2(y - d.cy, x - d.cx);
    let r = d.start.rotation + ((a1 - a0) * 180) / Math.PI;
    r = ((((r + 180) % 360) + 360) % 360) - 180;
    if (e.shiftKey) r = Math.round(r / 15) * 15;
    else for (const snap of [-180, -90, 0, 90, 180]) if (Math.abs(r - snap) < 3) r = snap;
    t.rotation = Math.round(r * 10) / 10;
  }
  // Con fotogramas clave, el cambio va al del cabezal (se crea si no existe).
  d.values = t;
  tl.previewProps([d.id], t);
}

async function onUp() {
  const d = drag.value;
  drag.value = null;
  guides.value = { v: false, h: false };
  if (!d || !Object.keys(d.values).length) {
    tl.lookPreview = null;
    return;
  }
  const label = d.mode === "move" ? "Mover en el cuadro" : d.mode === "scale" ? "Escalar" : "Girar";
  await tl.setProps([d.id], d.values, label);
}

const corners = [
  [-1, -1],
  [1, -1],
  [1, 1],
  [-1, 1],
] as const;
</script>

<template>
  <div
    ref="root"
    class="overlay"
    :class="{ active: !!drag }"
    @pointerdown="onDown"
    @pointermove="onMove"
    @pointerup="onUp"
    @pointercancel="onUp"
    @click.stop
  >
    <div v-if="guides.v" class="guide v" />
    <div v-if="guides.h" class="guide h" />
    <div
      v-if="box && selected"
      class="box"
      :style="{ left: `${box.cx}px`, top: `${box.cy}px`, width: `${box.w}px`, height: `${box.h}px`, transform: `translate(-50%, -50%) rotate(${box.rot}deg)` }"
    >
      <span
        v-for="c in corners"
        :key="c.join()"
        class="handle"
        :style="{ left: `${(c[0] + 1) * 50}%`, top: `${(c[1] + 1) * 50}%`, cursor: c[0] === c[1] ? 'nwse-resize' : 'nesw-resize' }"
        title="Arrastra para cambiar el tamaño"
        @pointerdown="begin($event, 'scale', selected)"
      />
      <span class="stem" />
      <span class="rotate" title="Arrastra para girar (Mayús: de 15 en 15°)" @pointerdown="begin($event, 'rotate', selected)" />
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: absolute;
  inset: 0;
  z-index: 99999;
  touch-action: none;
}

.overlay.active {
  cursor: grabbing;
}

.box {
  position: absolute;
  box-shadow:
    0 0 0 1px var(--accent),
    0 0 0 2px rgb(0 0 0 / 0.35);
  cursor: move;
  pointer-events: none;
}

.handle,
.rotate {
  position: absolute;
  width: 11px;
  height: 11px;
  margin: -6px 0 0 -6px;
  border-radius: 2px;
  background: #fff;
  box-shadow:
    0 0 0 1.5px var(--accent),
    0 1px 3px rgb(0 0 0 / 0.5);
  pointer-events: auto;
}

.rotate {
  left: 50%;
  top: -26px;
  border-radius: 50%;
  cursor: grab;
}

.stem {
  position: absolute;
  left: 50%;
  top: -20px;
  width: 1px;
  height: 20px;
  background: var(--accent);
}

.guide {
  position: absolute;
  background: #ff5ca8;
  pointer-events: none;
}

.guide.v {
  left: 50%;
  top: 0;
  bottom: 0;
  width: 1px;
}

.guide.h {
  top: 50%;
  left: 0;
  right: 0;
  height: 1px;
}
</style>
