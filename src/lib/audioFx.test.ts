import { describe, expect, it } from "vitest";
import { biquadParams, EQ_PRESETS, eqFilters } from "./audioFx";

describe("ecualización", () => {
  it("los preajustes son los del núcleo", () => {
    // Los mismos valores están en EqPreset::filters (timeline/style.rs).
    expect(EQ_PRESETS.map((p) => p.id)).toEqual(["none", "voice", "bassBoost", "bassCut", "treble", "radio"]);
    expect(eqFilters("voice").map((f) => [f.kind, f.freq, f.gain])).toEqual([
      ["highpass", 90, 0],
      ["peaking", 250, -2],
      ["peaking", 3000, 4],
    ]);
    expect(eqFilters(undefined)).toEqual([]);
  });

  it("la Q de los pasa altos va en dB en Web Audio", () => {
    expect(biquadParams(eqFilters("bassCut")[0]!).Q).toBeCloseTo(-3.0103, 3);
    expect(biquadParams(eqFilters("voice")[2]!)).toEqual({ type: "peaking", frequency: 3000, Q: 1, gain: 4 });
  });
});
