import { describe, expect, it } from "vitest";
import { binDescendants, binTree, filterMedia, rangeSelect, type LibraryQuery } from "./library";
import type { Bin, MediaItem, MediaRuntime } from "./types";

function media(id: string, name: string, extra: Partial<MediaItem> = {}): MediaItem {
  return {
    id,
    name,
    path: `/m/${name}`,
    kind: "video",
    fingerprint: { size: 100, hash: id },
    info: { container: "mp4", containerLong: "", duration: 10, bitRate: null, video: null, audio: null, videoStreamCount: 1, audioStreamCount: 0, creationTime: null },
    binId: null,
    favorite: false,
    importedAt: "2026-01-01T00:00:00Z",
    ...extra,
  };
}

const online: MediaRuntime = { online: true, changed: false, preview: "native", thumbnail: null, waveform: null, proxy: null, filmstrip: null };
const bins: Bin[] = [
  { id: "b1", name: "Planos", parentId: null },
  { id: "b2", name: "Exteriores", parentId: "b1" },
  { id: "b3", name: "Audio", parentId: null },
];
const items = [
  media("1", "Toma 10.mp4", { binId: "b1" }),
  media("2", "toma 2.mp4", { binId: "b2", favorite: true }),
  media("3", "Canción.mp3", { kind: "audio", duration: undefined } as Partial<MediaItem>),
  media("4", "Atardecer.mov"),
];
const runtime = { "1": online, "2": online, "3": { ...online, online: false }, "4": online };
const q = (over: Partial<LibraryQuery>): LibraryQuery => ({ scope: { kind: "all" }, search: "", kind: "all", sort: "name", descending: false, ...over });
const names = (l: MediaItem[]) => l.map((m) => m.name);

describe("library", () => {
  it("sorts names naturally (toma 2 before Toma 10)", () => {
    expect(names(filterMedia(items, runtime, bins, [], q({})))).toEqual(["Atardecer.mov", "Canción.mp3", "toma 2.mp4", "Toma 10.mp4"]);
  });

  it("searches ignoring case and accents", () => {
    expect(names(filterMedia(items, runtime, bins, [], q({ search: "cancion" })))).toEqual(["Canción.mp3"]);
  });

  it("scopes to a folder, and searching includes subfolders", () => {
    expect(names(filterMedia(items, runtime, bins, [], q({ scope: { kind: "bin", id: "b1" } })))).toEqual(["Toma 10.mp4"]);
    expect(names(filterMedia(items, runtime, bins, [], q({ scope: { kind: "bin", id: "b1" }, search: "toma" })))).toEqual(["toma 2.mp4", "Toma 10.mp4"]);
    expect(names(filterMedia(items, runtime, bins, [], q({ scope: { kind: "bin", id: null } })))).toEqual(["Atardecer.mov", "Canción.mp3"]);
  });

  it("filters favourites, missing media, kind and collections", () => {
    expect(names(filterMedia(items, runtime, bins, [], q({ scope: { kind: "favorites" } })))).toEqual(["toma 2.mp4"]);
    expect(names(filterMedia(items, runtime, bins, [], q({ scope: { kind: "missing" } })))).toEqual(["Canción.mp3"]);
    expect(names(filterMedia(items, runtime, bins, [], q({ kind: "audio" })))).toEqual(["Canción.mp3"]);
    const collections = [{ id: "c", name: "C", mediaIds: ["4", "1"] }];
    expect(names(filterMedia(items, runtime, bins, collections, q({ scope: { kind: "collection", id: "c" } })))).toEqual(["Atardecer.mov", "Toma 10.mp4"]);
  });

  it("selects ranges in visible order", () => {
    const visible = filterMedia(items, runtime, bins, [], q({}));
    expect(rangeSelect(visible, "1", "3")).toEqual(["3", "2", "1"]);
    expect(rangeSelect(visible, null, "3")).toEqual(["3"]);
  });

  it("builds the folder tree", () => {
    expect(binTree(bins).map((n) => `${n.depth}:${n.bin.name}`)).toEqual(["0:Audio", "0:Planos", "1:Exteriores"]);
    expect([...binDescendants(bins, "b1")].sort()).toEqual(["b1", "b2"]);
  });
});
