import { describe, expect, it } from "vitest";
import { biquadParams, echoTaps, EQ_PRESETS, eqFilters, noiseU32, reverbIr } from "./audioFx";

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

describe("efectos de voz", () => {
  it("coinciden con los valores de referencia del núcleo (VoiceFx)", () => {
    expect(noiseU32(0)).toBe(-0.7578458254593066);
    expect(noiseU32(12345)).toBe(0.8089294973315972);
    const room = reverbIr("room", 8000);
    expect(room.length).toBe(5600);
    expect(room[200]).toBeCloseTo(0.000069433714, 9);
    expect(reverbIr("hall", 8000)[5000]).toBeCloseTo(-0.0047021424, 9);
    const energy = (ir: Float32Array) => ir.reduce((s, v) => s + v * v, 0);
    expect(energy(reverbIr("hall", 44100))).toBeCloseTo(0.16, 5);
    expect(reverbIr("echo", 48000)).toHaveLength(0);
    expect(echoTaps("echo")).toEqual([
      [0.28, 0.45],
      [0.56, 0.2],
      [0.84, 0.09],
    ]);
    expect(echoTaps("none")).toEqual([]);
  });
});
