<script setup lang="ts">
import { computed } from "vue";

// Rectángulo con la proporción real del formato, para reconocerlo de un vistazo.
const props = withDefaults(defineProps<{ width: number; height: number; box?: number }>(), { box: 28 });
const size = computed(() => {
  const r = props.width / props.height;
  return r >= 1 ? { w: props.box, h: props.box / r } : { w: props.box * r, h: props.box };
});
</script>

<template>
  <span class="glyph" :style="{ width: `${box}px`, height: `${box}px` }" aria-hidden="true">
    <span class="frame" :style="{ width: `${size.w}px`, height: `${size.h}px` }" />
  </span>
</template>

<style scoped>
.glyph {
  display: inline-grid;
  place-items: center;
  flex: none;
}

.frame {
  border: 1.5px solid currentColor;
  border-radius: 3px;
}
</style>
