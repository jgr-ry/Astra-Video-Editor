<script setup lang="ts">
// Reserva el espacio de la línea de tiempo en la distribución definitiva.
// La edición multipista se implementa en la fase 2; aquí no hay controles
// que aparenten funcionar sin hacerlo.
</script>

<template>
  <section class="timeline" aria-label="Línea de tiempo">
    <header class="head">
      <h2>Línea de tiempo</h2>
    </header>
    <div class="body">
      <div class="lanes" aria-hidden="true">
        <div class="lane v" />
        <div class="lane v" />
        <div class="lane a" />
        <div class="lane a" />
      </div>
      <div class="note">
        <p class="n-title">La edición multipista llega en la fase 2</p>
        <p class="faint">Mientras tanto puedes importar, organizar y revisar tus medios. Todo lo que hagas se conserva en el proyecto.</p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.timeline {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
}

.head {
  display: flex;
  align-items: center;
  height: 36px;
  padding: 0 14px;
  border-bottom: 1px solid var(--line);
}

h2 {
  font-size: var(--fs-13);
  font-weight: var(--fw-semibold);
}

.body {
  position: relative;
  overflow: hidden;
}

.lanes {
  position: absolute;
  inset: 10px 14px;
  display: grid;
  grid-auto-rows: 1fr;
  gap: 4px;
  opacity: 0.55;
}

.lane {
  border-radius: 5px;
  background: repeating-linear-gradient(90deg, var(--line) 0 1px, transparent 1px 80px), var(--stage);
}

.lane.a {
  background: repeating-linear-gradient(90deg, var(--line) 0 1px, transparent 1px 80px), color-mix(in oklab, var(--stage) 85%, var(--accent));
}

.note {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  max-width: 460px;
  padding: 14px 18px;
  border-radius: var(--r-panel);
  background: var(--panel);
  box-shadow: 0 0 0 1px var(--line);
  text-align: center;
  font-size: var(--fs-12);
}

.n-title {
  margin-bottom: 4px;
  color: var(--text);
  font-size: var(--fs-13);
  font-weight: var(--fw-medium);
}
</style>
