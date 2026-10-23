import { describe, expect, it } from "vitest";
import { animate, colorMatrix, DEFAULT_MASK, fitSize, lookOf, maskAlpha, NEUTRAL_COLOR, transitionFrame } from "./look";

const apply = (m: number[][], rgb: [number, number, number]) => [0, 1, 2].map((i) => m[i]![0]! * rgb[0] + m[i]![1]! * rgb[1] + m[i]![2]! * rgb[2] + m[i]![4]!);

describe("colorMatrix (mismos casos que style.rs)", () => {
  it("es la identidad con valores neutros", () => {
    const m = colorMatrix(NEUTRAL_COLOR);
    m.forEach((row, i) => row.forEach((v, j) => expect(v).toBeCloseTo(i === j ? 1 : 0, 9)));
  });

  it("coincide con los valores de referencia del núcleo", () => {
    const g = apply(colorMatrix({ ...NEUTRAL_COLOR, saturation: 0 }), [1, 0, 0]);
    expect(g[0]).toBeCloseTo(0.213, 9);
    expect(g[1]).toBeCloseTo(0.213, 9);
    const v = apply(colorMatrix({ ...NEUTRAL_COLOR, contrast: 0.5, brightness: 1.2 }), [0.5, 0.25, 1]);
    expect(v[0]).toBeCloseTo(0.55, 9);
    expect(v[1]).toBeCloseTo(0.4, 9);
    expect(v[2]).toBeCloseTo(0.85, 9);
    const w = apply(colorMatrix({ ...NEUTRAL_COLOR, temperature: 1 }), [0.5, 0.5, 0.5]);
    expect(w[0]).toBeCloseTo(0.6, 9);
    expect(w[2]).toBeCloseTo(0.4, 9);
  });
});

describe("animaciones y transiciones", () => {
  it("fundidos y deslizamientos como en el núcleo", () => {
    const look = lookOf({ fadeIn: 10 });
    expect(animate(0, 30, look).opacity).toBeCloseTo(0.05, 9);
    expect(animate(29, 30, lookOf({ fadeOut: 10 })).opacity).toBeCloseTo(0.05, 9);
    const slide = lookOf({ animIn: { kind: "slideLeft", frames: 10 } });
    expect(animate(0, 30, slide).dx).toBeLessThan(-0.8);
    expect(animate(15, 30, slide).dx).toBe(0);
  });

  it("transiciones en los extremos", () => {
    expect(transitionFrame("dissolve", 0).inOpacity).toBe(0);
    expect(transitionFrame("dissolve", 1).inOpacity).toBe(1);
    const mid = transitionFrame("dipToBlack", 0.5);
    expect(mid.outOpacity).toBe(0);
    expect(mid.dip).toEqual([0, 1]);
    expect(transitionFrame("wipeRight", 0.25).inRect).toEqual([0, 0, 0.25, 1]);
  });

  it("encuadres", () => {
    expect(fitSize([1000, 1000], [1920, 1080], "contain")).toEqual([1080, 1080]);
    expect(fitSize([1000, 1000], [1920, 1080], "cover")).toEqual([1920, 1920]);
    expect(fitSize([1000, 1000], [1920, 1080], "stretch")).toEqual([1920, 1080]);
  });
});

describe("máscaras (mismos casos que style.rs)", () => {
  it("elipse con suavizado y rectángulo invertido", () => {
    const e = { ...DEFAULT_MASK, shape: "ellipse" as const, width: 0.5, height: 0.5, feather: 0.2 };
    expect(maskAlpha(e, 0.5, 0.5)).toBe(1);
    expect(maskAlpha(e, 0.7, 0.5)).toBeCloseTo(1, 9);
    expect(maskAlpha(e, 0.725, 0.5)).toBeCloseTo(0.5, 9);
    expect(maskAlpha(e, 0.9, 0.5)).toBe(0);
    const r = { ...e, shape: "rectangle" as const, feather: 0, invert: true };
    expect(maskAlpha(r, 0.5, 0.5)).toBe(0);
    expect(maskAlpha(r, 0.1, 0.1)).toBe(1);
  });
});
