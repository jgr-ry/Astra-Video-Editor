<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ChromaRenderer, type GlLook } from "@/lib/chromaGl";
import { logError } from "@/lib/log";

// Lienzo que muestra un vídeo o una imagen con la clave de color y la LUT
// aplicadas (WebGL). Con vídeo se redibuja en cada fotograma presentado
// (reproduciendo o al buscar).

const props = defineProps<{ source: HTMLVideoElement | HTMLImageElement | null; look: GlLook; filter?: string }>();

const canvas = ref<HTMLCanvasElement | null>(null);
let renderer: ChromaRenderer | null = null;
let frameHandle = 0;
let observer: ResizeObserver | undefined;

function draw() {
  if (renderer && props.source) renderer.render(props.source, props.look);
}

function loop() {
  const v = props.source;
  if (!(v instanceof HTMLVideoElement) || !("requestVideoFrameCallback" in v)) return;
  frameHandle = v.requestVideoFrameCallback(() => {
    draw();
    loop();
  });
}

function stopLoop(v: HTMLVideoElement | HTMLImageElement | null = props.source) {
  if (v instanceof HTMLVideoElement && "cancelVideoFrameCallback" in v) v.cancelVideoFrameCallback(frameHandle);
}

function attach(el: HTMLVideoElement | HTMLImageElement | null, old?: HTMLVideoElement | HTMLImageElement | null) {
  if (old) {
    old.removeEventListener("seeked", draw);
    old.removeEventListener("loadeddata", draw);
    old.removeEventListener("load", draw);
  }
  if (!el) return;
  el.addEventListener("seeked", draw);
  el.addEventListener("loadeddata", draw);
  el.addEventListener("load", draw);
  loop();
  draw();
}

function resize() {
  const c = canvas.value;
  if (!c) return;
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(2, Math.min(2560, Math.round(c.clientWidth * dpr)));
  const h = Math.max(2, Math.min(2560, Math.round(c.clientHeight * dpr)));
  if (c.width !== w || c.height !== h) {
    c.width = w;
    c.height = h;
    draw();
  }
}

onMounted(() => {
  if (!canvas.value) return;
  try {
    renderer = new ChromaRenderer(canvas.value);
  } catch (e) {
    logError(`Clave de color y LUT: ${e instanceof Error ? e.message : String(e)}`);
    return;
  }
  observer = new ResizeObserver(resize);
  observer.observe(canvas.value);
  resize();
  attach(props.source);
});

watch(
  () => props.source,
  (el, old) => {
    // El bucle pendiente es del elemento anterior.
    stopLoop(old);
    attach(el, old);
  },
);
watch(() => [props.look.chroma, props.look.lut?.table.key, props.look.lut?.intensity], draw, { deep: true });

onBeforeUnmount(() => {
  stopLoop();
  attach(null, props.source);
  observer?.disconnect();
  renderer?.dispose();
  renderer = null;
});
</script>

<template>
  <canvas ref="canvas" class="chroma fill" :style="{ filter }" />
</template>

<style scoped>
.chroma {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}
</style>
