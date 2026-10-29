import { describe, expect, it } from "vitest";
import { echoTaps, noiseU32, reverbIr } from "./audioFx";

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
