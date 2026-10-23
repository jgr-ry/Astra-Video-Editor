<script setup lang="ts">
// Lista de propiedades: etiqueta a la izquierda, valor a la derecha.
defineProps<{ title: string; rows: Array<{ label: string; value: string; hint?: string; tone?: "warn" | "ok" | "accent" }> }>();
</script>

<template>
  <section class="group">
    <h3>{{ title }}</h3>
    <dl>
      <template v-for="r in rows" :key="r.label">
        <dt>{{ r.label }}</dt>
        <dd :title="r.hint ?? r.value" :class="r.tone">{{ r.value }}</dd>
      </template>
    </dl>
    <slot />
  </section>
</template>

<style scoped>
.group {
  padding: 12px 14px;
  border-top: 1px solid var(--line);
}

h3 {
  margin-bottom: 8px;
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
  color: var(--text);
}

dl {
  display: grid;
  grid-template-columns: minmax(90px, auto) minmax(0, 1fr);
  gap: 5px 12px;
  margin: 0;
  font-size: var(--fs-12);
}

dt {
  color: var(--text-3);
}

dd {
  margin: 0;
  color: var(--text);
  text-align: right;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

dd.warn {
  color: var(--warn);
}

dd.ok {
  color: var(--ok);
}

dd.accent {
  color: var(--accent-text);
}
</style>
