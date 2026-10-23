<script setup lang="ts">
import { ref } from "vue";
import { ArrowRight, Download, FolderInput, Plus, Scissors, Sparkles } from "@lucide/vue";
import Modal from "@/components/common/Modal.vue";

const emit = defineEmits<{ close: [] }>();

const STEPS = [
  { icon: FolderInput, title: "Trae tus archivos", text: "Arrastra vídeos, fotos y música a la ventana, o pulsa Importar. Astra nunca modifica tus originales." },
  { icon: Plus, title: "Ponlos en la línea de tiempo", text: "Pulsa + en una miniatura para añadirla donde está el cabezal, o arrástrala abajo, a la línea de tiempo." },
  { icon: Scissors, title: "Corta y ordena", text: "Pulsa S para dividir en el cabezal, arrastra los bordes para recortar y mueve los clips para reordenarlos." },
  { icon: Sparkles, title: "Dale estilo", text: "En Títulos, Transiciones y Efectos, arrastra lo que te guste encima de tus clips. Retócalo en el inspector de la derecha." },
  { icon: Download, title: "Exporta", text: "Pulsa Exportar (arriba a la derecha), elige el formato y listo. Puedes seguir editando mientras se exporta." },
];
const step = ref(0);
</script>

<template>
  <Modal title="Primeros pasos" :width="520" @close="emit('close')">
    <div class="steps">
      <div class="dots" role="tablist" aria-label="Pasos">
        <button
          v-for="(s, i) in STEPS"
          :key="s.title"
          type="button"
          role="tab"
          class="dot"
          :class="{ on: i === step }"
          :aria-selected="i === step"
          :aria-label="`Paso ${i + 1}: ${s.title}`"
          @click="step = i"
        />
      </div>
      <div class="card" aria-live="polite">
        <component :is="STEPS[step]!.icon" :size="34" class="icon" />
        <p class="n faint num">Paso {{ step + 1 }} de {{ STEPS.length }}</p>
        <h3>{{ STEPS[step]!.title }}</h3>
        <p class="text">{{ STEPS[step]!.text }}</p>
      </div>
    </div>
    <template #footer>
      <button type="button" class="btn" @click="emit('close')">Cerrar</button>
      <button v-if="step < STEPS.length - 1" type="button" class="btn primary" @click="step++">Siguiente<ArrowRight :size="14" /></button>
      <button v-else type="button" class="btn primary" @click="emit('close')">Empezar a editar</button>
    </template>
  </Modal>
</template>

<style scoped>
.steps {
  display: grid;
  gap: 18px;
}

.dots {
  display: flex;
  justify-content: center;
  gap: 8px;
}

.dot {
  width: 8px;
  height: 8px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: var(--line-strong);
  cursor: pointer;
}

.dot.on {
  width: 22px;
  border-radius: 4px;
  background: var(--accent);
}

.card {
  display: grid;
  justify-items: center;
  gap: 6px;
  min-height: 190px;
  padding: 10px 24px;
  text-align: center;
}

.icon {
  margin-bottom: 6px;
  color: var(--accent);
}

.n {
  font-size: var(--fs-11);
}

h3 {
  font-size: var(--fs-15, 15px);
  font-weight: var(--fw-semibold);
}

.text {
  max-width: 40ch;
  color: var(--text-2);
  font-size: var(--fs-13);
  line-height: 1.5;
}

.btn.primary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
</style>
