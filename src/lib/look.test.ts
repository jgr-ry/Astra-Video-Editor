import type { ColorWheels, EffectKind } from "./types";
import { describe, expect, it } from "vitest";
import { animate, BARS, TRANSITION_GROUPS, layoutPresets, DEFAULT_FILL, fillCss, fillT, revealProgress, revealRects, applyChroma, blendChannel, chromaParams, DEFAULT_CHROMA, BLINDS, evalKeys, transformAt, upsertKey, colorMatrix, DEFAULT_MASK, fitSize, insidePolygons, lookOf, maskAlpha, NEUTRAL_COLOR, polygonsPath, TRANSITIONS, transitionFrame, type TransitionFrame, wheelTransfer, wheelApply, wheelsNeutral, NEUTRAL_WHEELS, applyEffect, CLIP_EFFECTS, mergeLook, type AnimatedState, softAlpha, softMaskCss, SOFT_WIDTH } from "./look";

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

  it("el catálogo incluye las 59 transiciones del núcleo, sin repetir", () => {
    expect(TRANSITIONS).toHaveLength(59);
    // Todos los grupos están en el orden de los catálogos.
    expect(TRANSITIONS.every((t) => TRANSITION_GROUPS.includes(t.group))).toBe(true);
    expect(new Set(TRANSITIONS.map((t) => t.kind)).size).toBe(59);
  });

  it("cada transición empieza en el saliente y termina en el entrante", () => {
    const grid: Array<[number, number]> = [];
    for (let i = 0; i < 10; i++) for (let j = 0; j < 10; j++) grid.push([(i + 0.5) / 10, (j + 0.5) / 10]);
    const visible = (f: TransitionFrame, x: number, y: number) => {
      const [x0, y0, x1, y1] = f.inRect;
      const inRect = x >= x0 && x < x1 && y >= y0 && y < y1;
      const asp = 16 / 9;
      const inIris = f.inIris == null || Math.hypot((x - 0.5) * asp, y - 0.5) <= (f.inIris * Math.hypot(asp, 1)) / 2;
      const inPolys = f.inPolys == null || insidePolygons(f.inPolys, x, y);
      const inSoft = f.inSoft == null || softAlpha(f.inSoft, x * asp, y, asp, 1) > 0;
      return f.inOpacity > 0 && inRect && inIris && inPolys && inSoft;
    };
    // -0 y 0 son lo mismo aquí.
    const z = (v: number) => v + 0;
    for (const { kind } of TRANSITIONS) {
      const a = transitionFrame(kind, 0);
      expect([a.outOpacity, a.outOffset.map(z), a.outScale, z(a.outRotation), a.outBlur], kind).toEqual([1, [0, 0], 1, 0, 0]);
      const hidden = Math.abs(a.inOffset[0]) >= 1 || Math.abs(a.inOffset[1]) >= 1 || grid.every(([x, y]) => !visible(a, x, y));
      expect(hidden, kind).toBe(true);
      const b = transitionFrame(kind, 1);
      expect([b.inOpacity, b.inOffset.map(z), b.inScale, z(b.inRotation), b.inBlur], kind).toEqual([1, [0, 0], 1, 0, 0]);
      expect(grid.every(([x, y]) => visible(b, x, y)), kind).toBe(true);
      // Sin efectos en los extremos.
      expect([a.outStretch, a.outMotionBlur.map(z), z(a.outRgbSplit)], kind).toEqual([[1, 1], [0, 0], 0]);
      expect([b.inStretch, b.inMotionBlur.map(z), z(b.inRgbSplit)], kind).toEqual([[1, 1], [0, 0], 0]);
      expect([...a.glows, ...b.glows].every((g) => g.alpha === 0), kind).toBe(true);
    }
  });

  it("transiciones al estilo CapCut: mismos valores de referencia que el núcleo", () => {
    // Los mismos casos están en capcut_style_transitions_match_shared_reference_values (style.rs).
    const sw = transitionFrame("swipeLeft", 0.5);
    expect(sw.outOffset).toEqual([-0.5, 0]);
    expect(sw.inOffset).toEqual([0.5, 0]);
    expect(sw.outMotionBlur[0]).toBeCloseTo(0.1, 9);
    const gl = transitionFrame("glitch", 0.3);
    expect(gl.inOffset[0]).toBeCloseTo(-0.01701787453598047, 9);
    expect(gl.inOffset[1]).toBeCloseTo(0.0001256461140015889, 9);
    expect(gl.inStretch[0]).toBeCloseTo(0.9934188396602036, 9);
    expect(gl.inRgbSplit).toBeCloseTo(0.015, 9);
    expect([gl.outOpacity, gl.inOpacity]).toEqual([1, 0]);
    const sh = transitionFrame("shake", 0.4);
    expect(sh.outOffset[0]).toBeCloseTo(0.02526133823288354, 9);
    expect(sh.outOffset[1]).toBeCloseTo(0.021352394385651008, 9);
    expect(sh.outRotation).toBeCloseTo(-0.014935092467102, 9);
    expect(transitionFrame("bounceUp", 0.5).inOffset[1]).toBeCloseTo(-0.08769749999999998, 9);
    // Formas (sin deformarse con el formato del cuadro).
    const star = transitionFrame("star", 0.4, 16 / 9).inPolys![0]![0]!;
    expect(star[0]).toBeCloseTo(0.23217430292190383, 12);
    expect(star[1]).toBeCloseTo(0.14855268036953984, 12);
    const heart = transitionFrame("heart", 0.5, 16 / 9).inPolys![0]![12]!;
    expect(heart[0]).toBeCloseTo(1.0619661148169128, 12);
    expect(heart[1]).toBeCloseTo(0.03793897226164933, 12);
    const cross = transitionFrame("cross", 0.6, 9 / 16).inPolys![0]![3]!;
    expect(cross[0]).toBeCloseTo(3.2130473027946773, 12);
    expect(cross[1]).toBeCloseTo(1.1252092999441101, 12);
    const fl = transitionFrame("flipV", 0.25);
    expect(fl.outStretch[0]).toBe(1);
    expect(fl.outStretch[1]).toBeCloseTo(Math.SQRT1_2, 9);
    expect(fl.outScale).toBeCloseTo(0.925, 9);
    const ll = transitionFrame("lightLeak", 0.25).glows;
    expect(ll).toHaveLength(2);
    expect(ll[0]!.alpha).toBeCloseTo(0.675, 9);
    expect(ll[0]!.cx).toBeCloseTo(0.15, 9);
    expect(ll[1]!.cx).toBeCloseTo(0.9, 9);
    const bars = transitionFrame("bars", 0.5).inPolys!;
    expect(bars).toHaveLength(BARS);
    const io = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
    expect(bars[0]![2]![1]).toBeCloseTo(io(0.5 / 0.7), 9);
    expect(bars[1]![0]![1]).toBeCloseTo(1 - io(0.44 / 0.7), 9);
    const pz = transitionFrame("punchZoom", 0.75);
    expect(pz.inScale).toBeCloseTo(1.25 - 0.25 * 0.875, 9);
    expect(pz.outScale).toBeCloseTo(1.25, 9);
  });

  it("transiciones nuevas: mismos valores de referencia que el núcleo", () => {
    // Los mismos casos están en crates/astra-core/src/timeline/style.rs.
    const c = transitionFrame("crossZoom", 0.5);
    expect(c.outScale).toBeCloseTo(1.5, 9);
    expect(c.inScale).toBeCloseTo(1.5, 9);
    expect(c.inOpacity).toBeCloseTo(0.5, 9);
    const b = transitionFrame("blindsV", 0.5).inPolys!;
    expect(b).toHaveLength(BLINDS);
    expect(b[1]).toEqual([[0.125, 0], [0.1875, 0], [0.1875, 1], [0.125, 1]]);
    const k = transitionFrame("clockWipe", 0.25).inPolys!;
    expect(insidePolygons(k, 0.75, 0.25)).toBe(true);
    expect(insidePolygons(k, 0.25, 0.25)).toBe(false);
    expect(transitionFrame("flash", 0.5, 1).flash).toEqual([1, 1]);
    const w = transitionFrame("whipLeft", 0.5, 1);
    expect(w.outOffset[0]).toBeCloseTo(-0.5, 9);
    expect(w.inBlur).toBeCloseTo(0.04, 9);
    expect(polygonsPath([[[0, 0], [1, 0], [0, 1]]])).toBe("M0 0L1 0L0 1Z");
    expect(polygonsPath([])).toBe("M0 0Z");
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

  it("fotogramas clave: mismos valores de referencia que el núcleo", () => {
    // Los mismos casos están en crates/astra-core/src/timeline/style.rs.
    const keys = [
      { frame: 10, value: 0, ease: "linear" as const },
      { frame: 20, value: 1 },
      { frame: 30, value: 0, ease: "hold" as const },
      { frame: 40, value: 5, ease: "linear" as const },
    ];
    expect(evalKeys([], 3)).toBeNull();
    expect(evalKeys(keys, 0)).toBe(0);
    expect(evalKeys(keys, 15)).toBe(0.5);
    expect(evalKeys(keys, 20)).toBe(1);
    expect(evalKeys(keys, 22.5)).toBeCloseTo(1 - 4 * Math.pow(0.25, 3), 12);
    expect(evalKeys(keys, 39)).toBe(0);
    expect(evalKeys(keys, 50)).toBe(5);
    const look = lookOf({ keyframes: { scale: [{ frame: 0, value: 1, ease: "linear" }, { frame: 10, value: 2, ease: "linear" }] } });
    expect(transformAt(look, 5).scale).toBe(1.5);
  });

  it("insertar un fotograma clave conserva el orden y su curva", () => {
    const keys = upsertKey([{ frame: 0, value: 0 }, { frame: 20, value: 1, ease: "hold" }], 10, 0.5);
    expect(keys.map((k) => k.frame)).toEqual([0, 10, 20]);
    expect(upsertKey(keys, 20, 2)[2]).toEqual({ frame: 20, value: 2, ease: "hold" });
    expect(upsertKey(keys, 10, 0.7, "linear")[1]).toEqual({ frame: 10, value: 0.7, ease: "linear" });
  });

  it("modos de fusión y croma: mismos valores de referencia que el núcleo", () => {
    // Los mismos casos están en crates/astra-core/src/timeline/style.rs.
    expect(blendChannel("multiply", 0.8, 0.4)).toBeCloseTo(0.32, 6);
    expect(blendChannel("screen", 0.8, 0.4)).toBeCloseTo(0.88, 6);
    expect(blendChannel("overlay", 0.8, 0.4)).toBeCloseTo(0.76, 6);
    expect(blendChannel("add", 0.8, 0.4)).toBe(1);
    expect(blendChannel("difference", 0.8, 0.4)).toBeCloseTo(0.4, 6);
    const p = chromaParams(DEFAULT_CHROMA)!;
    expect(applyChroma(p, [0, 1, 0])[1]).toBe(0);
    expect(applyChroma(p, [1, 1, 1])[1]).toBe(1);
    expect(applyChroma(p, [0.8, 0.3, 0.2])).toEqual([[0.8, 0.3, 0.2], 1]);
    expect(applyChroma(p, [0.2, 0.75, 0.2])[1]).toBeCloseTo(0.5, 5);
    expect(chromaParams({ ...DEFAULT_CHROMA, color: "#808080" })).toBeNull();
  });

  it("aparición de textos: mismos valores que el núcleo", () => {
    const u = (x0: number, x1: number, word: number, line: number) => ({ x0, x1, y0: line * 0.5, y1: line * 0.5 + 0.5, word, line });
    // «ab c» / «d»: 4 zonas, 3 palabras, 2 líneas.
    const units = [u(0, 0.3, 0, 0), u(0.3, 0.6, 0, 0), u(0.6, 0.8, 0, 0), u(0.8, 1, 1, 0), u(0, 1, 2, 1)];
    expect(revealRects(units, "typewriter", 0.4)).toHaveLength(2);
    expect(revealRects(units, "words", 0.5)).toHaveLength(4);
    expect(revealRects(units, "lines", 0.5)).toHaveLength(4);
    expect(revealRects(units, "typewriter", 0)).toHaveLength(0);
    expect(revealProgress({ kind: "typewriter", frames: 30 }, 29.5)).toBeNull();
    expect(revealProgress({ kind: "typewriter", frames: 30 }, 5)).toBeCloseTo(5.5 / 30, 9);
    expect(revealProgress({ kind: "none", frames: 30 }, 5)).toBeNull();
  });
});

describe("fondos (mismos casos que fills_follow_the_css_gradient_geometry)", () => {
  it("sigue la geometría de los degradados de CSS", () => {
    const lin = { ...DEFAULT_FILL, kind: "linear" as const, angle: 90 };
    expect(fillT(lin, 0, 50, 200, 100)).toBeCloseTo(0, 9);
    expect(fillT(lin, 100, 10, 200, 100)).toBeCloseTo(0.5, 9);
    expect(fillT(lin, 200, 50, 200, 100)).toBeCloseTo(1, 9);
    expect(fillT({ ...lin, angle: 180 }, 100, 25, 200, 100)).toBeCloseTo(0.25, 9);
    const diag = { ...lin, angle: 45 };
    expect(fillT(diag, 0, 100, 200, 100)).toBeCloseTo(0, 9);
    expect(fillT(diag, 200, 0, 200, 100)).toBeCloseTo(1, 9);
    const rad = { ...DEFAULT_FILL, kind: "radial" as const };
    expect(fillT(rad, 100, 50, 200, 100)).toBe(0);
    expect(fillT(rad, 0, 0, 200, 100)).toBeCloseTo(1, 9);
  });

  it("se traduce a CSS", () => {
    expect(fillCss({ ...DEFAULT_FILL, color: "#000000" })).toBe("#000000");
    expect(fillCss({ kind: "linear", color: "#ff0000", color2: "#0000ff", angle: 45 })).toBe("linear-gradient(45deg, #ff0000, #0000ff)");
    expect(fillCss({ kind: "radial", color: "#ff0000", color2: "#0000ff", angle: 0 })).toBe("radial-gradient(circle farthest-corner at center, #ff0000, #0000ff)");
  });
});

describe("composiciones", () => {
  it("dejan el mismo margen en horizontal y en vertical, dentro del cuadro", () => {
    const [w, h] = [1920, 1080];
    for (const p of layoutPresets(w / h).filter((x) => x.id.startsWith("pip"))) {
      const { left, top, width, height } = p.box;
      const right = 1 - left - width;
      const bottom = 1 - top - height;
      expect(Math.min(left, right) * w).toBeCloseTo(0.04 * w, 6);
      expect(Math.min(top, bottom) * h).toBeCloseTo(0.04 * w, 6);
      // La caja coincide con la transformación (centro desplazado por x, y del cuadro).
      expect(left + width / 2 - 0.5).toBeCloseTo(p.patch.transform!.x!, 9);
      expect(top + height / 2 - 0.5).toBeCloseTo(p.patch.transform!.y!, 9);
    }
  });

  it("la pantalla dividida recorta los lados y llena su mitad", () => {
    const l = layoutPresets(16 / 9).find((p) => p.id === "split-l")!;
    expect(l.patch.crop).toEqual({ left: 0.25, top: 0, right: 0.25, bottom: 0 });
    // Lo que queda visible (la mitad central) se centra en la mitad izquierda.
    expect(l.patch.transform!.x).toBe(-0.25);
    expect(l.patch.keyframes).toEqual({ x: [], y: [], scale: [] });
  });
});

describe("animaciones de entrada y salida (mismos casos que el núcleo)", () => {
  const kinds = ["rotate", "bounce", "blurIn", "swing", "drop", "swipeIn", "stretchIn", "flip", "spiral", "shake", "glitch"] as const;
  it("terminan con el clip en su sitio y empiezan sin verse", () => {
    for (const kind of kinds) {
      const look = lookOf({ animIn: { kind, frames: 30 } });
      const s = animate(40, 100, look);
      expect([s.opacity, s.dx + 0, s.dy + 0, s.scale, s.rotation + 0, s.blur], kind).toEqual([1, 0, 0, 1, 0, 0]);
      expect([s.motionBlur.map((v) => v + 0), s.stretch, s.rgbSplit + 0], kind).toEqual([[0, 0], [1, 1], 0]);
      const first = animate(-0.5, 100, look);
      const hidden = first.opacity <= 0 || Math.abs(first.dx) >= 1 || Math.abs(first.dy) >= 1 || first.stretch[0] <= 0;
      expect(hidden, kind).toBe(true);
      const out = animate(99.5, 100, lookOf({ animOut: { kind, frames: 30 } }));
      expect(out.opacity <= 0 || Math.abs(out.dx) >= 1 || Math.abs(out.dy) >= 1 || out.stretch[0] <= 0, kind).toBe(true);
    }
  });

  it("coinciden con los valores de referencia", () => {
    const at = (kind: (typeof kinds)[number]) => animate(9, 100, lookOf({ animIn: { kind, frames: 30 } }));
    expect(at("rotate").rotation).toBeCloseTo(-57.43416666666667, 9);
    expect(at("rotate").scale).toBeCloseTo(0.8404606481481481, 9);
    expect(at("bounce").scale).toBeCloseTo(0.9527686783981482, 9);
    expect(at("swing").rotation).toBeCloseTo(-9.223911669669036, 9);
    expect(at("drop").dy).toBeCloseTo(-0.24164930555555564, 9);
    expect(at("glitch").dx).toBeCloseTo(-0.012064361505770251, 9);
    expect(at("glitch").rgbSplit).toBeCloseTo(0.0205, 9);
  });
});

describe("ruedas de color", () => {
  it("coinciden con los valores de referencia del núcleo (ColorWheels)", () => {
    const w: ColorWheels = { lift: [0.1, 0, -0.05], gamma: [1.2, 1, 0.8], gain: [1.1, 0.9, 1] };
    const [s, i, e] = wheelTransfer(w, 0);
    expect(s).toBeCloseTo(0.9900000000000001, 12);
    expect(i).toBeCloseTo(0.11000000000000001, 12);
    expect(e).toBeCloseTo(0.8333333333333334, 12);
    expect(wheelApply(w, 0, 0.3)).toBeCloseTo(0.47278316937950327, 12);
    expect(wheelApply(w, 1, 0.7)).toBeCloseTo(0.63, 12);
    expect(wheelApply(w, 2, 0.02)).toBe(0);
    expect(wheelApply(w, 2, 0.5)).toBeCloseTo(0.3943365313847017, 12);
    expect(wheelsNeutral(undefined)).toBe(true);
    expect(wheelsNeutral(NEUTRAL_WHEELS)).toBe(true);
    expect(wheelsNeutral(w)).toBe(false);
  });
});

describe("efectos de vídeo", () => {
  const neutral = (): AnimatedState => ({ opacity: 1, dx: 0, dy: 0, scale: 1, rotation: 0, blur: 0, motionBlur: [0, 0], stretch: [1, 1], rgbSplit: 0 });
  const at = (kind: EffectKind, t: number) => {
    const st = neutral();
    applyEffect(st, { kind, intensity: 0.8, speed: 1 }, t);
    return st;
  };
  it("coinciden con los valores de referencia del núcleo (ClipEffect::apply)", () => {
    const s = at("shake", 0.37);
    expect(s.dx).toBeCloseTo(0.005870721907204586, 12);
    expect(s.dy).toBeCloseTo(-0.004282502540314004, 12);
    expect(s.rotation).toBeCloseTo(1.0171010204956459, 12);
    expect(s.scale).toBeCloseTo(1.032, 12);
    const g = at("glitch", 0.05);
    expect(g.dx).toBeCloseTo(-0.00846206063877689, 12);
    expect(g.stretch[0]).toBeCloseTo(0.9887172524816308, 12);
    expect(g.rgbSplit).toBeCloseTo(0.010441373759184594, 12);
    expect(at("glitch", 0.3)).toEqual(neutral());
    expect(at("zoomPulse", 0.6).scale).toBeCloseTo(1.0129213771516579, 12);
    expect(at("heartbeat", 0.1).scale).toBeCloseTo(1.040902969624544, 12);
    expect(at("flicker", 0.3).opacity).toBeCloseTo(0.8863104404264819, 12);
    const f = at("float", 1.3);
    expect(f.dy).toBeCloseTo(-0.0015039988027716516, 12);
    expect(f.rotation).toBeCloseTo(0.6442463085688974, 12);
    expect(CLIP_EFFECTS).toHaveLength(9);
  });
});

describe("parches de las ruedas de color", () => {
  it("cambiar una rueda conserva las otras de cada clip", () => {
    const base = { color: { wheels: { lift: [0.1, 0, 0] as [number, number, number], gain: [1, 1, 0.8] as [number, number, number] } } };
    const merged = mergeLook(base, { color: { wheels: { gamma: [1.2, 1, 1] } } });
    expect(merged.color!.wheels).toEqual({ lift: [0.1, 0, 0], gain: [1, 1, 0.8], gamma: [1.2, 1, 1] });
    expect(wheelsNeutral({ gamma: [1, 1, 1] })).toBe(true);
    expect(wheelsNeutral({ gamma: [1.1, 1, 1] })).toBe(false);
  });
});

describe("bordes suaves", () => {
  it("coinciden con los valores de referencia del núcleo (SoftEdge::alpha)", () => {
    const lin = { kind: "linear" as const, angle: 90, from: 0.3, to: 0.6 };
    expect(softAlpha(lin, 0.45 * 16, 4, 16, 9)).toBeCloseTo(0.5, 12);
    expect(softAlpha(lin, 1, 4, 16, 9)).toBe(1);
    expect(softAlpha(lin, 15, 4, 16, 9)).toBe(0);
    expect(softAlpha({ kind: "linear", angle: 135, from: 0.2, to: 0.7 }, 5, 3, 16, 9)).toBeCloseTo(0.76, 12);
    expect(softAlpha({ kind: "radial", from: 0.1, to: 0.5 }, 11, 2, 16, 9)).toBeCloseTo(0.18637147556950326, 12);
    expect(transitionFrame("softWipeRight", 0.5).inSoft).toEqual({ kind: "linear", angle: 90, from: 0.5 - SOFT_WIDTH / 2, to: 0.5 + SOFT_WIDTH / 2 });
    expect(transitionFrame("softIris", 1).inSoft).toBeNull();
    expect(softMaskCss(lin)).toBe("linear-gradient(90deg, #000 30%, transparent 60%)");
  });
});
