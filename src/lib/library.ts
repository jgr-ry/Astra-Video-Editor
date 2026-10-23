// Filtrado y ordenación de la biblioteca (funciones puras, probadas).

import type { Bin, Collection, MediaItem, MediaKind, MediaRuntime, Uuid } from "./types";

export type LibraryScope =
  | { kind: "all" }
  | { kind: "favorites" }
  | { kind: "missing" }
  | { kind: "bin"; id: Uuid | null }
  | { kind: "collection"; id: Uuid };

export type SortKey = "name" | "imported" | "duration" | "size" | "kind";

export interface LibraryQuery {
  scope: LibraryScope;
  search: string;
  kind: MediaKind | "all";
  sort: SortKey;
  descending: boolean;
}

/** Normaliza para buscar sin distinguir mayúsculas ni tildes. */
export function normalize(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** IDs de una carpeta y todas sus subcarpetas. */
export function binDescendants(bins: Bin[], root: Uuid): Set<Uuid> {
  const out = new Set<Uuid>([root]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const b of bins) {
      if (b.parentId && out.has(b.parentId) && !out.has(b.id)) {
        out.add(b.id);
        grew = true;
      }
    }
  }
  return out;
}

export function filterMedia(
  media: MediaItem[],
  runtime: Record<Uuid, MediaRuntime>,
  bins: Bin[],
  collections: Collection[],
  q: LibraryQuery,
): MediaItem[] {
  let list = media;
  const s = q.scope;
  if (s.kind === "favorites") list = list.filter((m) => m.favorite);
  else if (s.kind === "missing") list = list.filter((m) => runtime[m.id] && !runtime[m.id]!.online);
  else if (s.kind === "bin") {
    // Al buscar dentro de una carpeta se incluyen sus subcarpetas.
    if (s.id === null) list = q.search ? list : list.filter((m) => m.binId === null);
    else {
      const ids = q.search ? binDescendants(bins, s.id) : new Set([s.id]);
      list = list.filter((m) => m.binId !== null && ids.has(m.binId));
    }
  } else if (s.kind === "collection") {
    const c = collections.find((c) => c.id === s.id);
    const ids = new Set(c?.mediaIds ?? []);
    list = list.filter((m) => ids.has(m.id));
  }
  if (q.kind !== "all") list = list.filter((m) => m.kind === q.kind);
  if (q.search.trim()) {
    const needle = normalize(q.search.trim());
    list = list.filter((m) => normalize(m.name).includes(needle));
  }
  return sortMedia(list, q.sort, q.descending);
}

const collator = new Intl.Collator("es", { numeric: true, sensitivity: "base" });
const KIND_ORDER: Record<MediaKind, number> = { video: 0, image: 1, audio: 2 };

export function sortMedia(list: MediaItem[], key: SortKey, descending: boolean): MediaItem[] {
  const dir = descending ? -1 : 1;
  const byName = (a: MediaItem, b: MediaItem) => collator.compare(a.name, b.name);
  return [...list].sort((a, b) => {
    let c = 0;
    switch (key) {
      case "name":
        c = byName(a, b);
        break;
      case "imported":
        c = a.importedAt.localeCompare(b.importedAt);
        break;
      case "duration":
        c = (a.info.duration ?? 0) - (b.info.duration ?? 0);
        break;
      case "size":
        c = a.fingerprint.size - b.fingerprint.size;
        break;
      case "kind":
        c = KIND_ORDER[a.kind] - KIND_ORDER[b.kind];
        break;
    }
    return c !== 0 ? c * dir : byName(a, b);
  });
}

/** Selección con Mayús: todos los elementos entre el ancla y el destino (en el orden visible). */
export function rangeSelect(visible: MediaItem[], anchor: Uuid | null, target: Uuid): Uuid[] {
  const ids = visible.map((m) => m.id);
  const b = ids.indexOf(target);
  const a = anchor ? ids.indexOf(anchor) : -1;
  if (a < 0 || b < 0) return [target];
  const [from, to] = a < b ? [a, b] : [b, a];
  return ids.slice(from, to + 1);
}

/** Carpetas ordenadas en árbol, con su profundidad, para pintarlas en lista. */
export function binTree(bins: Bin[]): Array<{ bin: Bin; depth: number; hasChildren: boolean }> {
  const children = new Map<Uuid | null, Bin[]>();
  for (const b of bins) {
    const list = children.get(b.parentId) ?? [];
    list.push(b);
    children.set(b.parentId, list);
  }
  for (const list of children.values()) list.sort((x, y) => collator.compare(x.name, y.name));
  const out: Array<{ bin: Bin; depth: number; hasChildren: boolean }> = [];
  const visit = (parent: Uuid | null, depth: number) => {
    for (const b of children.get(parent) ?? []) {
      out.push({ bin: b, depth, hasChildren: (children.get(b.id)?.length ?? 0) > 0 });
      visit(b.id, depth + 1);
    }
  };
  visit(null, 0);
  return out;
}
