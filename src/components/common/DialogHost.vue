<script setup lang="ts">
import { useDialogs } from "@/stores/dialogs";
import Modal from "./Modal.vue";

const dialogs = useDialogs();
</script>

<template>
  <Modal
    v-if="dialogs.current"
    :key="dialogs.current.title"
    :title="dialogs.current.title"
    :width="440"
    described-by="confirm-message"
    @close="dialogs.answer(dialogs.current!.cancelId)"
  >
    <p v-if="dialogs.current.message" id="confirm-message" class="message">{{ dialogs.current.message }}</p>
    <p v-if="dialogs.current.detail" class="detail">{{ dialogs.current.detail }}</p>
    <template #footer>
      <button
        v-for="b in dialogs.current.buttons"
        :key="b.id"
        type="button"
        class="btn"
        :class="b.kind"
        @click="dialogs.answer(b.id)"
      >
        {{ b.label }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.message {
  color: var(--text-2);
  max-width: 62ch;
}

.detail {
  margin-top: var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-control);
  background: var(--stage);
  color: var(--text-2);
  font-size: var(--fs-12);
  white-space: pre-wrap;
}
</style>
