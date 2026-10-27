import { describe, expect, it } from "vitest";
import { curveIntegral, curveProgress, curveRange, curveRelativeSpeed, curveRoomAfter, curveRoomBefore, presetPoints, reshapeClip, SPEED_PRESETS, sourceUsAt, speedAt } from "./speed";
import { sourceSecondsAt, trimBounds } from "./timeline";
import type { Clip, MediaItem, SpeedCurve, Timeline } from "./types";

const R = { num: 30, den: 1 };

function clip(over: Partial<Clip> = {}): Clip {
  return { id: "c", source: { type: "media", mediaId: "m" }, start: 0, duration: 90, sourceInUs: 0, speed: 1, enabled: true, muted: false, audioDetached: false, volume: 1, ...over };
}

describe("curvas de velocidad", () => {
  it("coinciden con los valores de referencia del núcleo (timeline/speed.rs)", () => {
    const h: SpeedCurve = { preset: "hero" };
    const w: SpeedCurve = { preset: "montage", from: 0.2, to: 0.7 };
    expect(curveProgress(h, 0.3)).toBeCloseTo(0.3823008849557522, 12);
    expect(curveRelativeSpeed(h, 0.5)).toBeCloseTo(0.17699115044247787, 12);
    expect(curveProgress(w, 0.4)).toBeCloseTo(0.3225806451612904, 12);
    expect(curveRelativeSpeed(w, 0.1)).toBeCloseTo(1.1290322580645162, 12);
    expect(curveIntegral("bullet", 0.55)).toBeCloseTo(0.5108695652173915, 12);
    expect(curveProgress({ preset: "flashIn" }, -0.2)).toBeCloseTo(-0.5245901639344263, 12);
  });

  it("todas tienen media 1 y nunca se paran", () => {
    expect(SPEED_PRESETS).toHaveLength(8);
    for (const { kind } of SPEED_PRESETS) {
      expect(curveIntegral(kind, 1)).toBeCloseTo(1, 12);
      expect(Math.min(...presetPoints(kind).map((p) => p[1]))).toBeGreaterThan(0);
    }
  });

  it("el clip recorre el mismo medio que sin curva, a otro ritmo", () => {
    const c = clip({ speed: 2, sourceInUs: 500_000, speedCurve: { preset: "bullet" } });
    // Del principio al final: 3 s × 2 de medio.
    expect(sourceUsAt(c, 0, R)).toBeCloseTo(500_000, 6);
    expect(sourceUsAt(c, 90, R)).toBeCloseTo(6_500_000, 6);
    // En el centro, casi parado; la velocidad instantánea sigue la curva.
    expect(speedAt(c, 45)).toBeLessThan(0.5);
    expect(speedAt(c, 0)).toBeGreaterThan(2);
    expect(sourceSecondsAt(c, 45, R)).toBeCloseTo(3.5, 6);
  });

  it("los límites de recorte tienen en cuenta la velocidad de los extremos", () => {
    // Acelerar: al principio va a 0,4 × la media; por detrás a 2 ×.
    const c = clip({ start: 60, sourceInUs: 400_000, speedCurve: { preset: "speedUp" } });
    const before = curveRoomBefore(c, R);
    expect(sourceUsAt(c, -before, R)).toBeGreaterThanOrEqual(-0.5);
    expect(sourceUsAt(c, -before - 1, R)).toBeLessThan(-0.5);
    const total = 5_000_000;
    const after = curveRoomAfter(c, total, R);
    expect(sourceUsAt(c, 90 + after, R)).toBeLessThanOrEqual(total + 0.5);
    expect(sourceUsAt(c, 90 + after + 1, R)).toBeGreaterThan(total + 0.5);
    const tl: Timeline = { tracks: [{ id: "t", kind: "video", name: "V1", locked: false, hidden: false, muted: false, height: "normal", clips: [c] }], markers: [] } as unknown as Timeline;
    const media = new Map<string, MediaItem>([["m", { id: "m", kind: "video", info: { duration: 5 } } as unknown as MediaItem]]);
    expect(trimBounds(tl, "c", "start", false, media, R)).toEqual([60 - before, 149]);
    expect(trimBounds(tl, "c", "end", false, media, R)).toEqual([61, 150 + after]);
  });
});

describe("recortar con curva", () => {
  it("cada parte sigue mostrando lo mismo en cada fotograma (como Clip::reshape)", () => {
    const c = clip({ sourceInUs: 1_000_000, speed: 1.5, speedCurve: { preset: "hero" } });
    const right = { ...c, start: 40, ...reshapeClip(c, 40, 90, R) };
    const left = { ...c, ...reshapeClip(c, 0, 40, R) };
    for (const f of [0, 10, 39]) expect(sourceUsAt(left, f, R)).toBeCloseTo(sourceUsAt(c, f, R), 0);
    for (const f of [40, 60, 89]) expect(sourceUsAt(right, f - 40, R)).toBeCloseTo(sourceUsAt(c, f, R), 0);
    expect(speedAt(right, 10)).toBeCloseTo(speedAt(c, 50), 6);
  });
});

describe("rango de una curva", () => {
  it("usa los vértices de la ventana, como SpeedCurve::range", () => {
    const [lo, hi] = curveRange({ preset: "montage", from: 0.2, to: 0.7 });
    expect(lo).toBeCloseTo(0.4838709677419355, 12);
    expect(hi).toBeCloseTo(1.774193548387097, 12);
  });
});
