<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { X } from "@lucide/vue";

const props = withDefaults(
  defineProps<{ title: string; width?: number; closable?: boolean; describedBy?: string }>(),
  { width: 460, closable: true },
);
const emit = defineEmits<{ close: [] }>();

const panel = ref<HTMLElement | null>(null);
let previouslyFocused: HTMLElement | null = null;
const titleId = `modal-${Math.random().toString(36).slice(2)}`;

function focusable(): HTMLElement[] {
  return panel.value
    ? [...panel.value.querySelectorAll<HTMLElement>("button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])")].filter(
        (el) => !el.hasAttribute("disabled"),
      )
    : [];
}

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape" && props.closable) {
    e.stopPropagation();
    emit("close");
  } else if (e.key === "Tab") {
    // Mantiene el foco dentro del diálogo.
    const list = focusable();
    if (!list.length) return;
    const first = list[0]!;
    const last = list[list.length - 1]!;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
}

onMounted(async () => {
  previouslyFocused = document.activeElement as HTMLElement | null;
  await nextTick();
  const auto = panel.value?.querySelector<HTMLElement>("[autofocus], [data-autofocus]");
  (auto ?? focusable().find((el) => el.classList.contains("primary")) ?? focusable()[0])?.focus();
});

onBeforeUnmount(() => previouslyFocused?.focus?.());
</script>

<template>
  <Teleport to="body">
    <div class="scrim" data-modal @pointerdown.self="closable && emit('close')">
      <section
        ref="panel"
        class="dialog"
        role="dialog"
        aria-modal="true"
        :aria-labelledby="titleId"
        :aria-describedby="describedBy"
        :style="{ width: `min(${width}px, calc(100vw - 48px))` }"
        @keydown="onKey"
      >
        <header class="head">
          <h2 :id="titleId">{{ title }}</h2>
          <button v-if="closable" type="button" class="icon-btn" aria-label="Cerrar" @click="emit('close')"><X /></button>
        </header>
        <div class="body"><slot /></div>
        <footer v-if="$slots.footer" class="foot"><slot name="footer" /></footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.scrim {
  position: fixed;
  inset: 0;
  z-index: 85;
  display: grid;
  place-items: center;
  padding: 24px;
  background: var(--scrim);
  animation: fade var(--dur-med) var(--ease-out);
}

.dialog {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
  max-height: calc(100vh - 48px);
  border-radius: var(--r-dialog);
  background: var(--panel);
  box-shadow: var(--shadow-dialog);
  animation: pop var(--dur-med) var(--ease-out);
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  padding: var(--sp-4) var(--sp-4) var(--sp-2) var(--sp-5);
}

h2 {
  font-size: var(--fs-15);
  font-weight: var(--fw-semibold);
  line-height: var(--lh-tight);
}

.body {
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-2) var(--sp-5) var(--sp-5);
}

.foot {
  display: flex;
  justify-content: flex-end;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-5);
  border-top: 1px solid var(--line);
}

@keyframes fade {
  from {
    opacity: 0;
  }
}

@keyframes pop {
  from {
    opacity: 0;
    transform: translateY(6px) scale(0.985);
  }
}
</style>
