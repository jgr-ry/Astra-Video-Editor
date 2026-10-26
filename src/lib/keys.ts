// Utilidades de teclado.

/** `true` si el usuario está escribiendo (no deben dispararse atajos de una tecla). */
/** Tipos de `<input>` que no son para escribir: deslizadores, casillas, botones… */
const NON_TEXT_INPUTS = new Set(["range", "checkbox", "radio", "button", "submit", "reset", "color", "file", "image"]);

/** Teclas con las que se maneja un deslizador (no deben mover el cabezal). */
const SLIDER_KEYS = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"]);

export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  if (t instanceof HTMLInputElement) {
    if (t.type === "range") return SLIDER_KEYS.has(e.key);
    return !NON_TEXT_INPUTS.has(t.type);
  }
  return t.isContentEditable || t.tagName === "TEXTAREA" || t.tagName === "SELECT";
}

/** Combinación normalizada: «Ctrl+Shift+S», «Space», «ArrowLeft»… */
export function combo(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  let key = e.key;
  if (key === " ") key = "Space";
  else if (key.length === 1) key = key.toUpperCase();
  parts.push(key);
  return parts.join("+");
}

/** `true` si hay un diálogo modal abierto (los atajos del espacio de trabajo se pausan). */
export function modalOpen(): boolean {
  return document.querySelector("[data-modal]") != null;
}
