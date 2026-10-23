<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { peakLevels } from "@/lib/audioGraph";

// Medidor de nivel (pico) del bus maestro de la vista previa, en dBFS.
// Verde hasta −12 dB, ámbar hasta −3 dB y rojo por encima (riesgo de saturar).

const canvas = ref<HTMLCanvasElement | null>(null);
const levels = [-90, -90];
const holds = [-90, -90];
let holdUntil = [0, 0];
let raf = 0;

const MIN_DB = -48;
const toDb = (v: number) => (v <= 0 ? -90 : 20 * Math.log10(v));
const pos = (db: number) => Math.min(1, Math.max(0, (db - MIN_DB) / -MIN_DB));

function draw(now: number) {
  const c = canvas.value;
  raf = requestAnimationFrame(draw);
  if (!c) return;
  const peaks = peakLevels() ?? [0, 0];
  for (let i = 0; i < 2; i++) {
    const db = toDb(peaks[i]!);
    // Subida instantánea, caída de ~24 dB/s.
    levels[i] = Math.max(db, levels[i]! - 0.4);
    if (db >= holds[i]! || now > holdUntil[i]!) {
      holds[i] = db;
      holdUntil[i] = now + 1200;
    }
  }
  const dpr = window.devicePixelRatio || 1;
  const w = c.clientWidth * dpr;
  const h = c.clientHeight * dpr;
  if (c.width !== w || c.height !== h) {
    c.width = w;
    c.height = h;
  }
  const ctx = c.getContext("2d")!;
  ctx.clearRect(0, 0, w, h);
  const bar = (h - dpr) / 2;
  for (let i = 0; i < 2; i++) {
    const y = i * (bar + dpr);
    ctx.fillStyle = "rgba(255,255,255,0.08)";
    ctx.fillRect(0, y, w, bar);
    const x = pos(levels[i]!) * w;
    const g = ctx.createLinearGradient(0, 0, w, 0);
    g.addColorStop(0, "#3ccf7a");
    g.addColorStop(pos(-12), "#3ccf7a");
    g.addColorStop(pos(-6), "#f2b53d");
    g.addColorStop(pos(-1), "#ff5c5c");
    ctx.fillStyle = g;
    ctx.fillRect(0, y, x, bar);
    const hx = pos(holds[i]!) * w;
    if (holds[i]! > MIN_DB) {
      ctx.fillStyle = holds[i]! > -1 ? "#ff5c5c" : "rgba(255,255,255,0.8)";
      ctx.fillRect(Math.max(0, hx - dpr), y, dpr * 1.5, bar);
    }
  }
}

onMounted(() => (raf = requestAnimationFrame(draw)));
onBeforeUnmount(() => cancelAnimationFrame(raf));
</script>

<template>
  <canvas ref="canvas" class="meter" role="img" aria-label="Nivel de audio" title="Nivel de audio (pico): verde, normal; ámbar, alto; rojo, a punto de saturar" />
</template>

<style scoped>
.meter {
  width: 64px;
  height: 9px;
  border-radius: 2px;
}
</style>
