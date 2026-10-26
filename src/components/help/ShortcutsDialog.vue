<script setup lang="ts">
import Modal from "@/components/common/Modal.vue";

const emit = defineEmits<{ close: [] }>();

const GROUPS: Array<{ title: string; mouse?: boolean; items: Array<[string, string]> }> = [
  {
    title: "General",
    items: [
      ["Ctrl+N", "Nuevo proyecto"],
      ["Ctrl+O", "Abrir proyecto"],
      ["Ctrl+S", "Guardar"],
      ["Ctrl+Mayús+S", "Guardar como"],
      ["Ctrl+I", "Importar medios"],
      ["Ctrl+E", "Exportar"],
      ["Ctrl+W", "Cerrar proyecto"],
      ["Ctrl+Z / Ctrl+Y", "Deshacer / rehacer"],
      ["Ctrl+,", "Preferencias"],
      ["F11", "Pantalla completa"],
      ["F1", "Esta lista de atajos"],
    ],
  },
  {
    title: "Reproducción",
    items: [
      ["Espacio", "Reproducir o pausar"],
      ["J / K / L", "Retroceder / parar / avanzar (pulsa L varias veces para acelerar)"],
      ["← / →", "Fotograma anterior / siguiente"],
      ["Mayús+← / →", "Un segundo atrás / adelante"],
      ["Inicio / Fin", "Ir al principio / al final"],
      ["Mayús+F", "Monitor a pantalla completa"],
      ["M", "Silenciar (en el visor de medios)"],
    ],
  },
  {
    title: "Línea de tiempo",
    items: [
      ["S / Ctrl+B", "Dividir en el cabezal"],
      ["Supr", "Eliminar"],
      ["Mayús+Supr", "Eliminar y cerrar el hueco"],
      ["Ctrl+C / X / V", "Copiar / cortar / pegar"],
      ["Ctrl+Alt+C / V", "Copiar los efectos de un clip / pegarlos en otros"],
      ["Ctrl+D", "Duplicar"],
      ["Ctrl+A", "Seleccionar todo"],
      ["↑ / ↓", "Punto de edición anterior / siguiente"],
      ["M", "Añadir marcador"],
      ["I / O", "Marcar entrada / salida"],
      ["Ctrl+Mayús+X", "Quitar entrada y salida"],
      ["+ / −", "Acercar / alejar"],
      ["Mayús+Z", "Encajar la secuencia"],
      ["N", "Activar o desactivar el imán"],
    ],
  },
  {
    title: "Con el ratón",
    mouse: true,
    items: [
      ["Arrastrar un borde", "Recortar el clip"],
      ["Ctrl + arrastrar un borde", "Recortar desplazando lo que viene detrás"],
      ["Alt + arrastrar un corte", "Mover el corte entre dos clips (edición rodante)"],
      ["Alt + arrastrar un clip", "Deslizar su contenido sin moverlo"],
      ["Alt mientras arrastras", "Moverse sin imán"],
      ["Ctrl + rueda", "Zoom de la línea de tiempo"],
      ["Arrastrar en el monitor", "Mover, escalar o girar el clip seleccionado"],
    ],
  },
];
</script>

<template>
  <Modal title="Atajos de teclado" :width="760" @close="emit('close')">
    <div class="groups">
      <section v-for="g in GROUPS" :key="g.title" class="group">
        <h3>{{ g.title }}</h3>
        <dl>
          <template v-for="[k, d] in g.items" :key="k">
            <dt v-if="g.mouse" class="mouse">{{ k }}</dt>
            <dt v-else><kbd v-for="part in k.split(' / ')" :key="part">{{ part }}</kbd></dt>
            <dd>{{ d }}</dd>
          </template>
        </dl>
      </section>
    </div>
  </Modal>
</template>

<style scoped>
.groups {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 20px 28px;
  max-height: 64vh;
  overflow-y: auto;
}

h3 {
  margin-bottom: 8px;
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

dl {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 6px 12px;
  margin: 0;
  font-size: var(--fs-12);
}

dt {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: 4px;
  white-space: nowrap;
}

dt.mouse {
  display: block;
  max-width: 190px;
  white-space: normal;
  font-weight: var(--fw-medium, 500);
}

dd {
  margin: 0;
  color: var(--text-2);
}

kbd {
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--field);
  box-shadow: inset 0 -1px 0 var(--line-strong), inset 0 0 0 1px var(--line);
  font-family: inherit;
  font-size: var(--fs-11);
}

@media (max-width: 760px) {
  .groups {
    grid-template-columns: 1fr;
  }
}
</style>
