// Búsqueda tolerante en listas de la interfaz: sin distinguir mayúsculas ni tildes, y
// todas las palabras de la búsqueda tienen que aparecer (en cualquier orden).

export const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();

export function matches(query: string, ...texts: Array<string | undefined>): boolean {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = fold(texts.filter(Boolean).join(" "));
  return words.every((w) => hay.includes(w));
}
