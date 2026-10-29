import { describe, expect, it } from "vitest";
import { matches } from "./search";

describe("búsqueda en listas", () => {
  it("no distingue tildes ni mayúsculas y exige todas las palabras", () => {
    expect(matches("corazon", "Corazón")).toBe(true);
    expect(matches("ZOOM giro", "Zoom con giro")).toBe(true);
    expect(matches("zoom estrella", "Zoom con giro")).toBe(false);
    expect(matches("  ", "Cualquier cosa")).toBe(true);
    expect(matches("formas", "Estrella", "Formas")).toBe(true);
  });
});
