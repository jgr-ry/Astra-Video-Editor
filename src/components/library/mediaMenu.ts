import type { MediaItem } from "@/lib/types";
import type { MenuItem } from "@/stores/ui";
import { useProject } from "@/stores/project";
import { useJobs } from "@/stores/jobs";
import { binTree } from "@/lib/library";
import * as flows from "@/lib/workflows";
import { useTimeline } from "@/stores/timeline";

/** Menú contextual de uno o varios medios seleccionados. */
export function mediaMenu(items: MediaItem[]): MenuItem[] {
  const project = useProject();
  const jobs = useJobs();
  const p = project.project;
  if (!p || !items.length) return [];
  const ids = items.map((m) => m.id);
  const single = items.length === 1 ? items[0]! : null;
  const runtime = single ? project.runtime[single.id] : undefined;
  const allFav = items.every((m) => m.favorite);
  const scope = project.query.scope;

  const binItems: MenuItem[] = [
    { id: "root", label: "Raíz de la biblioteca", run: () => void project.moveToBin(ids, null) },
    ...binTree(p.bins).map(({ bin, depth }) => ({
      id: bin.id,
      label: `${" ".repeat(depth)}${bin.name}`,
      checked: items.every((m) => m.binId === bin.id),
      run: () => void project.moveToBin(ids, bin.id),
    })),
  ];
  const collectionItems: MenuItem[] = [
    ...p.collections.map((c) => ({ id: c.id, label: c.name, run: () => void project.addToCollection(c.id, ids) })),
    {
      id: "new-col",
      label: "Nueva colección con la selección",
      separatorBefore: p.collections.length > 0,
      run: () => void project.createCollection(nextName("Colección", p.collections.map((c) => c.name)), ids),
    },
  ];

  const timeline = useTimeline();
  const usable = items.filter((m) => project.runtime[m.id]?.online !== false);
  const menu: MenuItem[] = [];
  menu.push({ id: "add-playhead", label: "Añadir en el cabezal", shortcut: "+", disabled: !usable.length, run: () => void timeline.addMedia(usable.map((m) => m.id), "playhead") });
  menu.push({ id: "add-end", label: "Añadir al final de la línea de tiempo", disabled: !usable.length, run: () => void timeline.addMedia(usable.map((m) => m.id), "end") });
  if (single) {
    menu.push({ id: "preview", label: "Ver en el monitor", shortcut: "Intro", separatorBefore: true, run: () => project.preview(single.id) });
    menu.push({ id: "rename", label: "Cambiar nombre", shortcut: "F2", run: () => (project.renamingId = single.id) });
  }
  menu.push({
    id: "fav",
    label: allFav ? "Quitar de favoritos" : "Añadir a favoritos",
    shortcut: "F",
    run: () => void project.setFavorite(ids, !allFav),
  });
  menu.push({ id: "bin", label: "Mover a la carpeta", separatorBefore: true, children: binItems });
  menu.push({ id: "col", label: "Añadir a la colección", children: collectionItems });
  if (scope.kind === "collection") {
    menu.push({ id: "uncol", label: "Quitar de esta colección", run: () => void project.removeFromCollection(scope.id, ids) });
  }
  if (single) {
    menu.push({
      id: "reveal",
      label: "Mostrar en el Explorador",
      separatorBefore: true,
      disabled: !runtime?.online,
      run: () => void flows.revealInFolder(single.path),
    });
    if (runtime && !runtime.online) {
      menu.push({ id: "relink", label: "Localizar archivo…", run: () => void flows.relinkMedia(single.id) });
    } else if (single.kind !== "image" || runtime?.preview === "needsProxy") {
      const busy = !!jobs.forMedia(single.id, "proxy");
      menu.push({
        id: "proxy",
        label: busy ? "Generando proxy…" : runtime?.proxy ? "Regenerar proxy de previsualización" : "Crear proxy de previsualización",
        disabled: busy,
        run: () => void flows.generateProxy(single.id),
      });
    }
  }
  menu.push({
    id: "remove",
    label: items.length === 1 ? "Quitar del proyecto" : `Quitar ${items.length} medios del proyecto`,
    shortcut: "Supr",
    danger: true,
    separatorBefore: true,
    run: () => void project.removeMedia(ids),
  });
  return menu;
}

/** «Colección», «Colección 2»… sin repetir nombres existentes. */
export function nextName(base: string, existing: string[]): string {
  const taken = new Set(existing.map((n) => n.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) {
    const n = `${base} ${i}`;
    if (!taken.has(n.toLowerCase())) return n;
  }
}
