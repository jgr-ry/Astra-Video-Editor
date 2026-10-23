import { describe, expect, it } from "vitest";
import {
  audibleClipsAt,
  displayTracks,
  framesToUs,
  linkedIds,
  nextEditPoint,
  snap,
  snapMove,
  snapPoints,
  sourceSecondsAt,
  trimBounds,
  usToFramesFloor,
  videoLayersAt,
} from "./timeline";
import type { Clip, MediaItem, Timeline, Track } from "./types";

const r30 = { num: 30, den: 1 };
const ntsc = { num: 30000, den: 1001 };

function clip(id: string, start: number, duration: number, extra: Partial<Clip> = {}): Clip {
  return { id, source: { type: "media", mediaId: "m10" }, start, duration, sourceInUs: 0, speed: 1, enabled: true, muted: false, audioDetached: false, volume: 1, ...extra };
}

function track(id: string, kind: "video" | "audio", clips: Clip[], extra: Partial<Track> = {}): Track {
  return { id, kind, name: id, locked: false, hidden: false, muted: false, height: "medium", clips, ...extra };
}

function media(id: string, seconds: number, kind: "video" | "audio" = "video", audio = true): MediaItem {
  return {
    id,
    name: id,
    path: id,
    kind,
    fingerprint: { size: 1, hash: id },
    info: { container: "", containerLong: "", duration: seconds, bitRate: null, video: null, audio: audio ? { codec: "aac", codecLong: "", sampleRate: 48000, channels: 2, channelLayout: null, bitRate: null } : null, videoStreamCount: 1, audioStreamCount: audio ? 1 : 0, creationTime: null },
    binId: null,
    favorite: false,
    importedAt: "",
  };
}

const mediaMap = new Map([["m10", media("m10", 10)]]);

describe("timeline math", () => {
  it("converts frames and microseconds like the core", () => {
    expect(framesToUs(30, ntsc)).toBe(1_001_000);
    for (const f of [0, 1, 29, 1799]) expect(usToFramesFloor(framesToUs(f, ntsc), ntsc)).toBe(f);
    expect(sourceSecondsAt(clip("a", 100, 50, { sourceInUs: 2_000_000 }), 130, r30)).toBeCloseTo(3);
  });

  it("orders tracks for display: top video first, then audio", () => {
    const tl: Timeline = { tracks: [track("V1", "video", []), track("V2", "video", []), track("A1", "audio", [])], markers: [] };
    expect(displayTracks(tl).map((t) => t.id)).toEqual(["V2", "V1", "A1"]);
  });

  it("snaps to the nearest point within the threshold", () => {
    expect(snap(103, [0, 100, 200], 5)).toEqual({ frame: 100, snappedTo: 100 });
    expect(snap(110, [0, 100, 200], 5)).toEqual({ frame: 110, snappedTo: null });
    // Al mover, se pega el final del clip si está más cerca que el inicio.
    expect(snapMove([clip("a", 0, 50)], 148, [200], 5)).toEqual({ delta: 150, snappedTo: 200 });
  });

  it("collects snap points excluding the clips being moved", () => {
    const tl: Timeline = { tracks: [track("V1", "video", [clip("a", 10, 20), clip("b", 40, 10)])], markers: [{ id: "m", frame: 77, name: "", color: "#fff" }] };
    expect(snapPoints(tl, 5, new Set(["b"])).sort((x, y) => x - y)).toEqual([0, 5, 10, 30, 77]);
  });

  it("bounds trims like the core: neighbours, material and ripple", () => {
    const tl: Timeline = { tracks: [track("V1", "video", [clip("a", 0, 150, { sourceInUs: 2_000_000 }), clip("b", 200, 50)])], markers: [] };
    expect(trimBounds(tl, "a", "end", false, mediaMap, r30)).toEqual([1, 200]);
    expect(trimBounds(tl, "a", "end", true, mediaMap, r30)).toEqual([1, 240]); // 8 s de material restante
    expect(trimBounds(tl, "b", "start", false, mediaMap, r30)).toEqual([200, 249]);
    expect(trimBounds(tl, "a", "start", false, mediaMap, r30)).toEqual([0, 149]);
  });

  it("finds visible layers and audible clips", () => {
    const tl: Timeline = {
      tracks: [
        track("V1", "video", [clip("a", 0, 100)]),
        track("V2", "video", [clip("b", 50, 100)], { hidden: false }),
        track("V3", "video", [clip("c", 0, 100)], { hidden: true }),
        track("A1", "audio", [clip("s", 0, 100, { linkId: "L" })]),
      ],
      markers: [],
    };
    expect(videoLayersAt(tl, 60).map((l) => l.clip.id)).toEqual(["a", "b"]);
    expect(videoLayersAt(tl, 10).map((l) => l.clip.id)).toEqual(["a"]);
    // Ocultar la imagen de una pista no la silencia (eso es el botón de sonido).
    expect(audibleClipsAt(tl, 10, mediaMap).map((l) => l.clip.id)).toEqual(["a", "c", "s"]);
    tl.tracks[2]!.muted = true;
    tl.tracks[0]!.clips[0]!.audioDetached = true;
    expect(audibleClipsAt(tl, 10, mediaMap).map((l) => l.clip.id)).toEqual(["s"]);
  });

  it("navigates edit points and expands links", () => {
    const tl: Timeline = { tracks: [track("V1", "video", [clip("a", 0, 30, { linkId: "L" }), clip("b", 50, 10)]), track("A1", "audio", [clip("s", 0, 30, { linkId: "L" })])], markers: [] };
    expect(nextEditPoint(tl, 10, 1)).toBe(30);
    expect(nextEditPoint(tl, 50, -1)).toBe(30);
    expect(nextEditPoint(tl, 60, 1)).toBe(60);
    expect(linkedIds(tl, ["a"]).sort()).toEqual(["a", "s"]);
  });
});
