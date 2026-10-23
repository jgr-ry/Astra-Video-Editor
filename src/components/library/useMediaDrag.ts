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
  inZone: false,
});

const THRESHOLD = 5;

/** Zonas externas que aceptan medios (p. ej. la línea de tiempo). */
export interface DropZone {
  /** Se llama al mover el puntero; devuelve `true` si el puntero está sobre la zona. */
  hover(x: number, y: number, ids: Uuid[], ev: PointerEvent): boolean;
  /** Se llama al soltar sobre la zona. */
  drop(x: number, y: number, ids: Uuid[], ev: PointerEvent): void;
  /** El arrastre terminó o salió de la zona. */
  leave(): void;
}

const zones = new Set<DropZone>();

export function registerDropZone(zone: DropZone): () => void {
  zones.add(zone);
  return () => zones.delete(zone);
}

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
    let inZone = false;
    for (const z of zones) {
      if (!inZone && z.hover(ev.clientX, ev.clientY, ids, ev)) inZone = true;
      else z.leave();
    }
    dragState.inZone = inZone;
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
      const zone = [...zones].find((z) => z.hover(ev.clientX, ev.clientY, ids, ev));
      // Solo se despiden las demás zonas: la elegida conserva su estado para soltar.
      zones.forEach((z) => z !== zone && z.leave());
      if (zone) {
        zone.drop(ev.clientX, ev.clientY, ids, ev);
      } else if (t?.dataset.dropBin != null) {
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
      zones.forEach((z) => z.leave());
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
  dragState.inZone = false;
  dragState.active = false;
  dragState.ids = [];
  dragState.target = null;
}
