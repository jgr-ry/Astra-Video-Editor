import { describe, expect, it } from "vitest";
import { formatDuration, formatFps, formatTimecode, frameAt, frameToParts, secondsForFrame } from "./timecode";

const r30 = { num: 30, den: 1 };
const ntsc = { num: 30000, den: 1001 };
const r25 = { num: 25, den: 1 };

describe("timecode", () => {
  it("formats exact frame boundaries without float drift", () => {
    expect(formatTimecode(0, r30)).toBe("00:00:00:00");
    expect(formatTimecode(1, r30)).toBe("00:00:01:00");
    expect(formatTimecode(29 / 30, r30)).toBe("00:00:00:29");
    expect(formatTimecode(3661.5, r25)).toBe("01:01:01:12");
  });

  it("counts NTSC frames with a 30-frame timebase", () => {
    // 30 fotogramas a 29,97 duran algo más de un segundo.
    expect(frameAt(30 * 1001 / 30000, ntsc)).toBe(30);
    expect(frameToParts(30, ntsc).seconds).toBe("01");
  });

  it("seeks to the middle of a frame so the decoder lands on it", () => {
    for (const f of [0, 1, 29, 30, 1234]) {
      expect(frameAt(secondsForFrame(f, ntsc), ntsc)).toBe(f);
    }
  });

  it("pads frames to the width of the timebase", () => {
    expect(frameToParts(5, { num: 120, den: 1 }).frames).toBe("005");
  });

  it("formats durations and rates for people", () => {
    expect(formatDuration(5)).toBe("0:05");
    expect(formatDuration(245)).toBe("4:05");
    expect(formatDuration(3723)).toBe("1:02:03");
    expect(formatDuration(null)).toBe("—");
    expect(formatFps(ntsc)).toBe("29,97");
    expect(formatFps({ num: 24000, den: 1001 })).toBe("23,976");
    expect(formatFps(r25)).toBe("25");
  });
});
