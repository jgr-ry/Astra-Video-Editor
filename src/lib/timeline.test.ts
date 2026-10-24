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
  visualItems,
  windowProgress,
  audioFadeGain,
  xfadeInGain,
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
    // Con una pista en solo, solo suena esa (igual que en la exportación).
    tl.tracks[0]!.clips[0]!.audioDetached = false;
    tl.tracks[0]!.solo = true;
    expect(audibleClipsAt(tl, 10, mediaMap).map((l) => l.clip.id)).toEqual(["a"]);
  });

  it("crossfades audio clips with constant power, like render/plan.rs", () => {
    const tl: Timeline = {
      tracks: [track("A1", "audio", [clip("a", 0, 45, { audioFadeOut: 20 }), clip("b", 45, 45)], { transitions: [{ id: "t", left: "a", right: "b", kind: "dissolve", frames: 30 }] })],
      markers: [],
    };
    // Los dos suenan en toda la transición (de 30 a 60), fuera de sus propios límites.
    expect(audibleClipsAt(tl, 32, mediaMap).map((l) => l.clip.id)).toEqual(["a", "b"]);
    expect(audibleClipsAt(tl, 59, mediaMap).map((l) => l.clip.id)).toEqual(["a", "b"]);
    expect(audibleClipsAt(tl, 60, mediaMap).map((l) => l.clip.id)).toEqual(["b"]);
    const [a, b] = audibleClipsAt(tl, 44, mediaMap);
    // En el centro, √½ cada uno (la suma de potencias es 1); el fundido propio de «a» no se suma.
    const ga = audioFadeGain(a!.clip, 44.5 - 0.5, a!.xIn, a!.xOut);
    const gb = audioFadeGain(b!.clip, 44.5 - 0.5, b!.xIn, b!.xOut);
    expect(ga * ga + gb * gb).toBeCloseTo(1, 9);
    expect(xfadeInGain(0.5)).toBeCloseTo(Math.SQRT1_2, 12);
    expect(xfadeInGain(-1)).toBe(0);
    expect(xfadeInGain(2)).toBe(1);
    // En las pistas de vídeo, el sonido no se alarga.
    tl.tracks[0]!.kind = "video";
    expect(audibleClipsAt(tl, 32, mediaMap).map((l) => l.clip.id)).toEqual(["a"]);
  });

  it("navigates edit points and expands links", () => {
    const tl: Timeline = { tracks: [track("V1", "video", [clip("a", 0, 30, { linkId: "L" }), clip("b", 50, 10)]), track("A1", "audio", [clip("s", 0, 30, { linkId: "L" })])], markers: [] };
    expect(nextEditPoint(tl, 10, 1)).toBe(30);
    expect(nextEditPoint(tl, 50, -1)).toBe(30);
    expect(nextEditPoint(tl, 60, 1)).toBe(60);
    expect(linkedIds(tl, ["a"]).sort()).toEqual(["a", "s"]);
  });

  it("amplía los clips de una transición como el núcleo", () => {
    const a = clip("a", 0, 60);
    const b = clip("b", 60, 60);
    const t: Timeline = {
      tracks: [track("v1", "video", [a, b], { transitions: [{ id: "t", left: "a", right: "b", kind: "dissolve", frames: 20 }] })],
      markers: [],
    };
    const items = visualItems(t);
    const ia = items.find((i) => i.clip.id === "a")!;
    const ib = items.find((i) => i.clip.id === "b")!;
    expect([ia.from, ia.to]).toEqual([0, 70]);
    expect([ib.from, ib.to]).toEqual([50, 120]);
    expect(windowProgress(ib.trIn, 50)).toBeCloseTo(0.025, 9);
    expect(windowProgress(ib.trIn, 70)).toBeNull();
  });

  it("fundidos de audio", () => {
    const c = clip("a", 10, 30, { audioFadeIn: 10, audioFadeOut: 10 });
    expect(audioFadeGain(c, 10)).toBeCloseTo(0.05, 9);
    expect(audioFadeGain(c, 25)).toBe(1);
    expect(audioFadeGain(c, 39)).toBeCloseTo(0.05, 9);
  });
});
