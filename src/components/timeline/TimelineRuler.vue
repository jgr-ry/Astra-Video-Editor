<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { frameToParts } from "@/lib/timecode";
import type { Rational } from "@/lib/types";

// Regla de tiempo dibujada en un canvas del tamaño visible (no de toda la línea
// de tiempo), así el coste no depende de la duración del proyecto.
const props = defineProps<{ zoom: number; scrollLeft: number; width: number; rate: Rational }>();

const canvas = ref<HTMLCanvasElement | null>(null);

// Intervalos posibles entre etiquetas, en segundos (y fotogramas si hay mucho zoom).
const STEPS_SECONDS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

function label(frame: number, showFrames: boolean): string {
  const p = frameToParts(frame, props.rate);
  const hms = p.hours !== "00" ? `${Number(p.hours)}:${p.minutes}:${p.seconds}` : `${p.minutes}:${p.seconds}`;
  return showFrames ? `${hms}:${p.frames}` : hms;
}

function draw() {
  const c = canvas.value;
  if (!c) return;
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, props.width);
  const h = c.clientHeight || 26;
  c.width = Math.round(w * dpr);
  c.height = Math.round(h * dpr);
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const css = getComputedStyle(document.documentElement);
  const text = css.getPropertyValue("--text-3").trim();
  const line = css.getPropertyValue("--line-strong").trim();
  ctx.font = `500 10px ${css.getPropertyValue("--font-ui")}`;
  ctx.textBaseline = "top";

  const fps = props.rate.num / props.rate.den;
  const pxPerSecond = props.zoom * fps;
  // Etiquetas separadas al menos ~90 px.
  let stepFrames: number;
  let showFrames = false;
  const minPx = 90;
  if (pxPerSecond >= minPx * 2) {
    // Mucho zoom: intervalos de fotogramas.
    const framesStep = [1, 2, 5, 10, 15].find((f) => f * props.zoom >= minPx) ?? Math.round(fps / 2);
    stepFrames = framesStep;
    showFrames = true;
  } else {
    const secs = STEPS_SECONDS.find((s) => s * pxPerSecond >= minPx) ?? 3600;
    stepFrames = Math.round(secs * fps);
  }
  const first = Math.floor(props.scrollLeft / props.zoom / stepFrames) * stepFrames;
  const last = (props.scrollLeft + w) / props.zoom;

  ctx.strokeStyle = line;
  ctx.fillStyle = text;
  ctx.beginPath();
  for (let f = first; f <= last + stepFrames; f += stepFrames) {
    const x = Math.round(f * props.zoom - props.scrollLeft) + 0.5;
    ctx.moveTo(x, h - 10);
    ctx.lineTo(x, h);
    if (f >= 0) ctx.fillText(label(f, showFrames), x + 4, 5);
    if (!showFrames) {
      for (let k = 1; k < 5; k++) {
        const mx = Math.round((f + (stepFrames / 5) * k) * props.zoom - props.scrollLeft) + 0.5;
        ctx.moveTo(mx, h - 4);
        ctx.lineTo(mx, h);
      }
    }
  }
  ctx.stroke();
}

watch(() => [props.zoom, props.scrollLeft, props.width, props.rate], draw);
const mq = window.matchMedia("(prefers-color-scheme: dark)");
const observer = new MutationObserver(draw);
onMounted(() => {
  draw();
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  mq.addEventListener("change", draw);
});
onBeforeUnmount(() => {
  observer.disconnect();
  mq.removeEventListener("change", draw);
});
</script>

<template>
  <canvas ref="canvas" class="ruler-canvas" :style="{ width: `${width}px` }" aria-hidden="true" />
</template>

<style scoped>
.ruler-canvas {
  display: block;
  height: 100%;
}
</style>
