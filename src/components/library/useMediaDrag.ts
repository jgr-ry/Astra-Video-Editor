import { reactive } from "vue";
import type { Uuid } from "@/lib/types";
import { useProject } from "@/stores/project";

// Arrastre interno de medios hacia carpetas y colecciones del árbol, con eventos
// de puntero. Los destinos se marcan con `data-drop-bin` / `data-drop-collection`.

export const dragState = reactive({
  active: false,
  ids: [] as Uuid[],
  x: 0,
  y: 0,
  label: "",
  target: null as string | null,
});

const THRESHOLD = 5;

function targetAt(x: number, y: number): HTMLElement | null {
  const el = document.elementFromPoint(x, y) as HTMLElement | null;
  return el?.closest<HTMLElement>("[data-drop-bin], [data-drop-collection]") ?? null;
}

export function startMediaDrag(e: PointerEvent, ids: Uuid[], label: string) {
  if (e.button !== 0) return;
  const sx = e.clientX;
  const sy = e.clientY;
  let started = false;

  const move = (ev: PointerEvent) => {
    if (!started && Math.hypot(ev.clientX - sx, ev.clientY - sy) < THRESHOLD) return;
    if (!started) {
      started = true;
      dragState.active = true;
      dragState.ids = ids;
      dragState.label = label;
      document.body.style.cursor = "grabbing";
    }
    dragState.x = ev.clientX;
    dragState.y = ev.clientY;
    const t = targetAt(ev.clientX, ev.clientY);
    dragState.target = t ? t.dataset.dropBin != null ? `bin:${t.dataset.dropBin}` : `col:${t.dataset.dropCollection}` : null;
  };

  const up = (ev: PointerEvent) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("keydown", esc);
    document.body.style.cursor = "";
    if (started) {
      // Evita que el clic final seleccione otra cosa.
      window.addEventListener("click", swallow, { capture: true, once: true });
      // Si no llega ningún clic, no debe quedarse esperando al siguiente.
      window.setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
      const t = targetAt(ev.clientX, ev.clientY);
      const project = useProject();
      if (t?.dataset.dropBin != null) {
        void project.moveToBin(ids, t.dataset.dropBin === "" ? null : t.dataset.dropBin);
      } else if (t?.dataset.dropCollection) {
        void project.addToCollection(t.dataset.dropCollection, ids);
      }
    }
    reset();
  };

  const esc = (ev: KeyboardEvent) => {
    if (ev.key === "Escape") {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", esc);
      document.body.style.cursor = "";
      reset();
    }
  };

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("keydown", esc);
}

function swallow(e: Event) {
  e.stopPropagation();
  e.preventDefault();
}

function reset() {
  dragState.active = false;
  dragState.ids = [];
  dragState.target = null;
}
