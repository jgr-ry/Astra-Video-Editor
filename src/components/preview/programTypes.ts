import type { TransitionWindow, VisualItem } from "@/lib/timeline";
import type { GlLook } from "@/lib/chromaGl";
import type { Clip, Look, Transform, Uuid } from "@/lib/types";

/** Elemento del monitor de programa para un clip (activo o precargado). */
export interface Slot {
  clip: Clip;
  mediaId: Uuid;
  kind: "video" | "image" | "audio" | "text" | "fill";
  /** Capa visual (null en los clips que solo suenan). */
  visual: VisualItem | null;
  /** Se ve en el fotograma actual. */
  visible: boolean;
  /** El elemento aporta sonido. */
  audible: boolean;
  /** Volumen de la pista del clip. */
  trackGain: number;
  /** Tramo en que suena y fundidos cruzados (los clips de las pistas de audio). */
  audio: { from: number; to: number; xIn: TransitionWindow | null; xOut: TransitionWindow | null } | null;
  src: string | null;
  proxy: boolean;
  offline: boolean;
  preparing: boolean;
}

/** Cómo se dibuja una capa en el fotograma actual (en píxeles del monitor). */
export interface LayerView {
  slot: Slot;
  look: Look;
  /** Transformación en el fotograma actual (con fotogramas clave). */
  tf: Transform;
  /** Máscara de la transición (en coordenadas del cuadro). */
  clipPath: string | undefined;
  /** Máscara de borde suave de la transición (degradado CSS sobre el cuadro). */
  softMask?: string;
  /** Polígonos de la transición, como `<clipPath>` SVG en fracciones del cuadro. */
  clipPoly: { id: string; d: string } | null;
  /** Caja del encuadre, antes de transformar. */
  box: { left: number; top: number; width: number; height: number };
  /** Centro tras desplazar y escala total. */
  center: [number, number];
  scale: number;
  transform: string;
  opacity: number;
  z: number;
  filter: string | undefined;
  /** Filtro SVG: desenfoque (horizontal y vertical, px), matriz de color, ruedas de color (tabla de 256 valores por canal), desenfoque estático y el de transiciones y movimiento y separación de colores (px). */
  filterDef: { id: string; matrix: string | null; wheels: string[] | null; staticBlur: number; blur: [number, number]; rgb: number } | null;
  /** Luces de la transición (fondos CSS, fusión «trama»), encima de la capa. */
  glows: string[];
  /** Estirado y giro con los que se dibuja (con transiciones y animaciones). */
  stretch: [number, number];
  drawnRotation: number;
  vignette: number;
  dip: { color: number; alpha: number } | null;
  textUrl: string | null;
  /** Aparición del texto: zonas visibles, como `<clipPath>` en fracciones de la imagen. */
  revealPoly: { id: string; d: string } | null;
  /** Imagen de la máscara (`mask-image`), si la hay. */
  maskUrl: string | null;
  /** `mix-blend-mode` (si no es el normal). */
  blend: import("vue").CSSProperties["mixBlendMode"];
  /** Recorte (`clip-path`), si lo hay. */
  crop: string | undefined;
  /** Clave de color y LUT (se dibujan con WebGL), si las hay. */
  gl: GlLook | null;
}
