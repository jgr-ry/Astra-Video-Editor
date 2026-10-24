<script setup lang="ts">
import { shallowRef, watch } from "vue";
import type { ChromaParams } from "@/lib/look";
import ChromaCanvas from "./ChromaCanvas.vue";

// Imagen fija con clave de color (un logotipo sobre fondo verde, p. ej.).
const props = defineProps<{ src: string; params: ChromaParams; filter?: string }>();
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
  <ChromaCanvas :source="img" :params="params" :filter="filter" />
</template>
