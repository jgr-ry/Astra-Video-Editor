import { reactive } from "vue";
import type { Fill, LookData, TextSpec, TransitionKind, Uuid } from "@/lib/types";
import { useProject } from "@/stores/project";

// Arrastre interno con eventos de puntero: medios hacia carpetas y colecciones
// del árbol (`data-drop-bin` / `data-drop-collection`) o hacia la línea de
// tiempo, y también títulos, fondos, transiciones y efectos desde sus paneles.

/** Lo que se arrastra. */
export type DragPayload =
  | { type: "media"; ids: Uuid[] }
  | { type: "title"; text: TextSpec; look: LookData }
  | { type: "fill"; fill: Fill; label: string }
  | { type: "transition"; kind: TransitionKind }
  | { type: "effect"; label: string; patch: LookData };

export const dragState = reactive({
  active: false,
  payload: null as DragPayload | null,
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
  hover(x: number, y: number, payload: DragPayload, ev: PointerEvent): boolean;
  /** Se llama al soltar sobre la zona. */
  drop(x: number, y: number, payload: DragPayload, ev: PointerEvent): void;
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
  startDrag(e, { type: "media", ids }, label);
}

export function startDrag(e: PointerEvent, payload: DragPayload, label: string) {
  if (e.button !== 0) return;
  const ids = payload.type === "media" ? payload.ids : [];
  const sx = e.clientX;
  const sy = e.clientY;
  let started = false;

  const move = (ev: PointerEvent) => {
    if (!started && Math.hypot(ev.clientX - sx, ev.clientY - sy) < THRESHOLD) return;
    if (!started) {
      started = true;
      dragState.active = true;
      dragState.ids = ids;
      dragState.payload = payload;
      dragState.label = label;
      document.body.style.cursor = "grabbing";
    }
    dragState.x = ev.clientX;
    dragState.y = ev.clientY;
    let inZone = false;
    for (const z of zones) {
      if (!inZone && z.hover(ev.clientX, ev.clientY, payload, ev)) inZone = true;
      else z.leave();
    }
    dragState.inZone = inZone;
    const t = payload.type === "media" ? targetAt(ev.clientX, ev.clientY) : null;
    dragState.target = t ? t.dataset.dropBin != null ? `bin:${t.dataset.dropBin}` : `col:${t.dataset.dropCollection}` : null;
  };

  const up = (ev: PointerEvent) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("keydown", esc, true);
    document.body.style.cursor = "";
    if (started) {
      // Evita que el clic final seleccione otra cosa.
      window.addEventListener("click", swallow, { capture: true, once: true });
      // Si no llega ningún clic, no debe quedarse esperando al siguiente.
      window.setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
      const t = payload.type === "media" ? targetAt(ev.clientX, ev.clientY) : null;
      const project = useProject();
      const zone = [...zones].find((z) => z.hover(ev.clientX, ev.clientY, payload, ev));
      // Solo se despiden las demás zonas: la elegida conserva su estado para soltar.
      zones.forEach((z) => z !== zone && z.leave());
      if (zone) {
        zone.drop(ev.clientX, ev.clientY, payload, ev);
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
      ev.preventDefault();
      ev.stopImmediatePropagation();
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", esc, true);
      document.body.style.cursor = "";
      zones.forEach((z) => z.leave());
      reset();
    }
  };

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  // En captura, para que Escape cancele el arrastre aunque el panel con el foco lo use.
  window.addEventListener("keydown", esc, true);
}

function swallow(e: Event) {
  e.stopPropagation();
  e.preventDefault();
}

function reset() {
  dragState.inZone = false;
  dragState.active = false;
  dragState.ids = [];
  dragState.payload = null;
  dragState.target = null;
}
