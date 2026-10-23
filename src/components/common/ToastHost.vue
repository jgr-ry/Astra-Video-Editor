<script setup lang="ts">
import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from "@lucide/vue";
import { useNotices } from "@/stores/notices";

const notices = useNotices();
const icons = { info: Info, success: CircleCheck, warning: TriangleAlert, error: CircleAlert } as const;
</script>

<template>
  <div class="toasts" role="region" aria-label="Avisos" aria-live="polite">
    <TransitionGroup name="toast">
      <div v-for="t in notices.toasts" :key="t.id" class="toast" :class="t.level" :role="t.level === 'error' ? 'alert' : 'status'">
        <component :is="icons[t.level]" class="ic" :size="16" />
        <div class="text">
          <p class="title">{{ t.title }}</p>
          <p v-if="t.detail" class="detail">{{ t.detail }}</p>
        </div>
        <button
          v-if="t.action"
          type="button"
          class="btn small action"
          @click="
            t.action.run();
            notices.dismiss(t.id);
          "
        >
          {{ t.action.label }}
        </button>
        <button type="button" class="icon-btn close" aria-label="Cerrar aviso" @click="notices.dismiss(t.id)"><X /></button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toasts {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: 95;
  display: grid;
  gap: 8px;
  width: min(380px, calc(100vw - 32px));
  pointer-events: none;
}

.toast {
  display: grid;
  grid-template-columns: auto 1fr auto auto;
  align-items: start;
  gap: 10px;
  padding: 10px 8px 10px 12px;
  border-radius: var(--r-panel);
  background: var(--raised);
  box-shadow: var(--shadow-pop);
  pointer-events: auto;
}

.ic {
  margin-top: 1px;
  color: var(--text-2);
}

.success .ic {
  color: var(--ok);
}

.warning .ic {
  color: var(--warn);
}

.error .ic {
  color: var(--danger);
}

.text {
  min-width: 0;
}

.title {
  font-weight: var(--fw-medium);
}

.detail {
  margin-top: 2px;
  color: var(--text-2);
  font-size: var(--fs-12);
  white-space: pre-line;
  overflow-wrap: anywhere;
  max-height: 120px;
  overflow-y: auto;
}

.action {
  margin-top: -2px;
}

.close {
  width: 24px;
  height: 24px;
  margin-top: -3px;
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity var(--dur-med), transform var(--dur-med) var(--ease-out);
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(8px);
}
</style>
