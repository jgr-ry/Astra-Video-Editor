import { describe, expect, it } from "vitest";
import { bucketize, parseWaveform } from "./waveform";

function awf(peaksPerSecond: number, pairs: [number, number][]): ArrayBuffer {
  const buf = new ArrayBuffer(16 + pairs.length * 2);
  const v = new DataView(buf);
  "AWF1".split("").forEach((c, i) => v.setUint8(i, c.charCodeAt(0)));
  v.setUint32(4, peaksPerSecond, true);
  v.setBigUint64(8, BigInt(pairs.length), true);
  pairs.forEach(([lo, hi], i) => {
    v.setInt8(16 + i * 2, lo);
    v.setInt8(17 + i * 2, hi);
  });
  return buf;
}

describe("waveform", () => {
  it("parses the AWF1 format written by astra-core", () => {
    const w = parseWaveform(awf(100, [[-10, 20], [-128, 127]]));
    expect(w.peaksPerSecond).toBe(100);
    expect(w.count).toBe(2);
    expect(Array.from(w.peaks)).toEqual([-10, 20, -128, 127]);
  });

  it("rejects corrupt data", () => {
    expect(() => parseWaveform(new ArrayBuffer(4))).toThrow();
    const bad = awf(100, [[0, 0]]);
    new DataView(bad).setUint8(0, 0);
    expect(() => parseWaveform(bad)).toThrow();
    expect(() => parseWaveform(awf(100, [[0, 0], [1, 1]]).slice(0, 18))).toThrow();
  });

  it("keeps the extremes when reducing to fewer columns", () => {
    const pairs: [number, number][] = Array.from({ length: 100 }, (_, i) => (i === 37 ? [-128, 127] : [-1, 1]));
    const cols = bucketize(parseWaveform(awf(100, pairs)), 4);
    // La columna que contiene el pico 37 conserva el valor máximo.
    expect(cols[1 * 2]).toBe(-1);
    expect(cols[1 * 2 + 1]).toBe(1);
    expect(cols[0 * 2 + 1]).toBeCloseTo(1 / 127);
  });
});
