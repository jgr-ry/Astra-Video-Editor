import { describe, expect, it } from "vitest";
import { EXPORT_PRESETS, joinPath, presetResolution, resolutionChoices, sanitizeFileName } from "./exportOptions";

describe("resolutionChoices", () => {
  it("ofrece la del proyecto y las habituales con la misma proporción", () => {
    const r = resolutionChoices(1920, 1080);
    expect(r[0]!.label).toBe("1920 × 1080 (proyecto)");
    expect(r.map((x) => x.key)).toEqual(["1920x1080", "3840x2160", "2560x1440", "1280x720", "960x540", "854x480", "640x360"]);
  });

  it("en vertical usa el lado corto como referencia", () => {
    const r = resolutionChoices(1080, 1920);
    expect(r.map((x) => x.key)).toContain("720x1280");
    expect(r.every((x) => x.width % 2 === 0 && x.height % 2 === 0)).toBe(true);
  });
});

describe("sanitizeFileName", () => {
  it("quita lo que Windows no admite", () => {
    expect(sanitizeFileName('Viaje: "Lisboa" 2/3?')).toBe("Viaje Lisboa 2 3");
    expect(sanitizeFileName("final. ")).toBe("final");
  });
});

describe("joinPath", () => {
  it("respeta el separador de la carpeta", () => {
    expect(joinPath("C:\\Vídeos", "a.mp4")).toBe("C:\\Vídeos\\a.mp4");
    expect(joinPath("/home/u/", "a.mp4")).toBe("/home/u/a.mp4");
  });
});

describe("preajustes de exportación", () => {
  it("eligen la resolución sin ampliar nunca el proyecto", () => {
    const fullHd = resolutionChoices(1920, 1080);
    const social = EXPORT_PRESETS.find((p) => p.id === "social")!;
    const small = EXPORT_PRESETS.find((p) => p.id === "small")!;
    expect(presetResolution(social, fullHd)).toBe("1920x1080");
    expect(presetResolution(small, fullHd)).toBe("1280x720");
    const vertical4k = resolutionChoices(2160, 3840);
    expect(presetResolution(social, vertical4k)).toBe("1080x1920");
    const tiny = resolutionChoices(640, 360);
    expect(presetResolution(small, tiny)).toBe("640x360");
  });
});
