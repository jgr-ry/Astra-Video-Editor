<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { acquireElement, releaseElement } from "@/lib/audioGraph";
import type { ChromaParams } from "@/lib/look";
import ChromaCanvas from "./ChromaCanvas.vue";

// Elemento <video>/<audio> reutilizable para el monitor de programa. Cada clip
// que entra en la ventana de precarga necesita uno; en vez de crear (y conectar
// al mezclador de Web Audio) un elemento nuevo cada vez, se toman de un grupo y
// se devuelven al salir, ya parados y sin archivo. Un elemento conectado con
// `createMediaElementSource` no se puede liberar, así que crearlos sin parar
// acabaría agotando memoria y decodificadores.

const props = defineProps<{
  kind: "video" | "audio";
  src: string;
  filter?: string;
  /** Clave de color: el vídeo se dibuja en un lienzo WebGL sin el color clave. */
  chroma?: ChromaParams | null;
  bindEl: (el: HTMLMediaElement | null) => void;
}>();
const emit = defineEmits<{ loadedmetadata: [Event]; error: [Event] }>();

const root = ref<HTMLElement | null>(null);
let el: HTMLMediaElement | null = null;
const video = shallowRef<HTMLVideoElement | null>(null);

/** Con croma, el vídeo sigue decodificándose pero no se ve: lo muestra el lienzo. */
function applyLook() {
  if (!el) return;
  el.style.filter = props.chroma ? "" : (props.filter ?? "");
  el.style.opacity = props.chroma ? "0" : "";
}
const onMeta = (e: Event) => emit("loadedmetadata", e);
const onErr = (e: Event) => emit("error", e);

onMounted(() => {
  el = acquireElement(props.kind);
  el.className = "fill";
  applyLook();
  el.addEventListener("loadedmetadata", onMeta);
  el.addEventListener("error", onErr);
  el.src = props.src;
  root.value?.appendChild(el);
  video.value = el instanceof HTMLVideoElement ? el : null;
  props.bindEl(el);
});

watch(
  () => props.src,
  (src) => {
    if (el && el.getAttribute("src") !== src) el.src = src;
  },
);

watch(() => [props.filter, !!props.chroma], applyLook);

onBeforeUnmount(() => {
  if (!el) return;
  el.removeEventListener("loadedmetadata", onMeta);
  el.removeEventListener("error", onErr);
  props.bindEl(null);
  el.style.opacity = "";
  video.value = null;
  releaseElement(el);
  el = null;
});
</script>

<template>
  <span ref="root" class="pooled">
    <ChromaCanvas v-if="chroma && video" :source="video" :params="chroma" :filter="filter" />
  </span>
</template>

<style scoped>
.pooled {
  position: absolute;
  inset: 0;
}

.pooled :deep(.fill) {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: fill;
}
</style>
