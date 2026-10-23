<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";

// Campo de texto para renombrar en el sitio. Intro confirma, Esc cancela.
const props = defineProps<{ value: string; label: string }>();
const emit = defineEmits<{ commit: [name: string]; cancel: [] }>();

const draft = ref(props.value);
const input = ref<HTMLInputElement | null>(null);
let done = false;

onMounted(async () => {
  await nextTick();
  const el = input.value;
  if (!el) return;
  el.focus();
  // Selecciona el nombre sin la extensión, como el Explorador de Windows.
  const dot = props.value.lastIndexOf(".");
  el.setSelectionRange(0, dot > 0 ? dot : props.value.length);
});

function commit() {
  if (done) return;
  done = true;
  const v = draft.value.trim();
  if (v && v !== props.value) emit("commit", v);
  else emit("cancel");
}

function cancel() {
  if (done) return;
  done = true;
  emit("cancel");
}
</script>

<template>
  <input
    ref="input"
    v-model="draft"
    class="rename"
    :aria-label="label"
    maxlength="200"
    @keydown.enter.stop.prevent="commit"
    @keydown.escape.stop.prevent="cancel"
    @keydown.stop
    @blur="commit"
    @click.stop
    @dblclick.stop
    @pointerdown.stop
  />
</template>

<style scoped>
.rename {
  width: 100%;
  height: 22px;
  padding: 0 4px;
  border: 1px solid var(--accent);
  border-radius: 4px;
  background: var(--stage);
  color: var(--text);
  font-size: var(--fs-12);
  outline: none;
}
</style>
