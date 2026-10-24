<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Check, ChevronRight } from "@lucide/vue";
import type { MenuItem } from "@/stores/ui";

const props = defineProps<{ items: MenuItem[]; autofocus?: boolean }>();
const emit = defineEmits<{ done: [] }>();

const root = ref<HTMLElement | null>(null);
const openSub = ref<string | null>(null);
const subFlip = ref(false);
/** Desplazamiento vertical del submenú para que no se salga por abajo de la ventana. */
const subShift = ref(0);
const subEl = ref<HTMLElement | null>(null);

watch(openSub, async (id) => {
  subShift.value = 0;
  if (!id) return;
  await nextTick();
  const r = subEl.value?.getBoundingClientRect();
  if (!r) return;
  const overflow = r.bottom - (window.innerHeight - 8);
  if (overflow > 0) subShift.value = -Math.min(overflow, Math.max(0, r.top - 8));
});

function activate(item: MenuItem) {
  if (item.disabled) return;
  if (item.children) {
    openSub.value = openSub.value === item.id ? null : item.id;
    return;
  }
  emit("done");
  item.run?.();
}

function buttons(): HTMLButtonElement[] {
  return root.value ? [...root.value.querySelectorAll<HTMLButtonElement>(":scope > li > button:not(:disabled)")] : [];
}

function onKey(e: KeyboardEvent) {
  const list = buttons();
  const i = list.indexOf(document.activeElement as HTMLButtonElement);
  if (e.key === "ArrowDown") {
    e.preventDefault();
    list[(i + 1) % list.length]?.focus();
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    list[(i - 1 + list.length) % list.length]?.focus();
  } else if (e.key === "Home") {
    e.preventDefault();
    list[0]?.focus();
  } else if (e.key === "End") {
    e.preventDefault();
    list[list.length - 1]?.focus();
  }
}

// Al ir en diagonal hacia un submenú abierto se pasa por otras opciones: el
// submenú espera un momento antes de cerrarse, por si el ratón llega a él.
let closeTimer = 0;
function cancelClose() {
  window.clearTimeout(closeTimer);
}

function hover(item: MenuItem, el: HTMLElement) {
  cancelClose();
  if (item.children && !item.disabled) {
    openSub.value = item.id;
    const r = el.getBoundingClientRect();
    subFlip.value = r.right + 240 > window.innerWidth;
  } else if (openSub.value) {
    closeTimer = window.setTimeout(() => (openSub.value = null), 300);
  }
}

onBeforeUnmount(cancelClose);

onMounted(async () => {
  if (props.autofocus) {
    await nextTick();
    buttons()[0]?.focus();
  }
});
</script>

<template>
  <ul ref="root" class="menu" role="menu" @keydown="onKey">
    <template v-for="item in items" :key="item.id">
      <li v-if="item.separatorBefore" class="sep" role="separator" />
      <li class="row" role="none">
        <button
          type="button"
          role="menuitem"
          :class="{ danger: item.danger, open: openSub === item.id }"
          :disabled="item.disabled"
          :aria-haspopup="item.children ? 'menu' : undefined"
          :aria-expanded="item.children ? openSub === item.id : undefined"
          @click="activate(item)"
          @mouseenter="hover(item, $event.currentTarget as HTMLElement)"
          @keydown.right.prevent="item.children && (openSub = item.id)"
        >
          <span class="check">
            <Check v-if="item.checked" :size="13" />
          </span>
          <span class="label">{{ item.label }}</span>
          <kbd v-if="item.shortcut">{{ item.shortcut }}</kbd>
          <ChevronRight v-if="item.children" :size="13" class="chev" />
        </button>
        <div
          v-if="item.children && openSub === item.id"
          :ref="(el) => (subEl = (el as HTMLElement | null) ?? null)"
          class="submenu"
          :class="{ flip: subFlip }"
          :style="subShift ? { transform: `translateY(${subShift}px)` } : undefined"
          @pointerenter="cancelClose"
        >
          <MenuList v-if="item.children.length" :items="item.children" @done="emit('done')" />
          <div v-else class="menu empty">Sin elementos</div>
        </div>
      </li>
    </template>
  </ul>
</template>

<style scoped>
.menu {
  width: max-content;
  min-width: 220px;
  max-width: 340px;
  margin: 0;
  padding: 5px;
  list-style: none;
  border-radius: 9px;
  background: var(--raised);
  box-shadow: var(--shadow-pop);
}

.menu.empty {
  padding: 8px 12px;
  color: var(--text-3);
  font-size: var(--fs-12);
}

.row {
  position: relative;
}

.sep {
  height: 1px;
  margin: 5px 6px;
  background: var(--line-strong);
}

button {
  display: grid;
  grid-template-columns: 16px 1fr auto auto;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 28px;
  padding: 0 8px 0 6px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text);
  font-size: var(--fs-13);
  text-align: left;
}

button:hover:not(:disabled),
button:focus-visible,
button.open {
  background: var(--accent);
  color: var(--on-accent);
  outline: none;
}

button:hover:not(:disabled) kbd,
button:focus-visible kbd {
  color: inherit;
  opacity: 0.8;
}

button:disabled {
  color: var(--text-3);
}

button.danger:not(:disabled) {
  color: var(--danger);
}

button.danger:hover:not(:disabled) {
  background: var(--danger);
  color: #fff;
}

.label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.check {
  display: grid;
  place-items: center;
}

.submenu {
  position: absolute;
  top: -5px;
  left: calc(100% + 2px);
  z-index: 2;
}

.submenu.flip {
  left: auto;
  right: calc(100% + 2px);
}
</style>
