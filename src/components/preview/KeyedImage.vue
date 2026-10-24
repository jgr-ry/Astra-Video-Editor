<script setup lang="ts">
import { shallowRef, watch } from "vue";
import type { GlLook } from "@/lib/chromaGl";
import ChromaCanvas from "./ChromaCanvas.vue";

// Imagen fija con clave de color (un logotipo sobre fondo verde, p. ej.) o LUT.
const props = defineProps<{ src: string; look: GlLook; filter?: string }>();
const img = shallowRef<HTMLImageElement | null>(null);

watch(
  () => props.src,
  (src) => {
    const el = new Image();
    el.crossOrigin = "anonymous";
    el.onload = () => (img.value = el);
    el.src = src;
  },
  { immediate: true },
);
</script>

<template>
  <ChromaCanvas :source="img" :look="look" :filter="filter" />
</template>
