import { describe, expect, it } from "vitest";
import { releasePage, RELEASES_URL, updateReason } from "./updates";

describe("actualizaciones", () => {
  it("explica cada código del núcleo y no deja ninguno en blanco", () => {
    expect(updateReason("unsaved")).toContain("Guarda el proyecto");
    // `api.ts` envuelve los códigos en un Error con el código como mensaje.
    expect(updateReason(new Error("network"))).toContain("conexión");
    expect(updateReason("otra cosa")).toBe("No se pudo completar la actualización.");
    expect(updateReason(undefined)).toBe("No se pudo completar la actualización.");
  });

  it("enlaza solo a páginas del repositorio", () => {
    expect(releasePage("0.2.0")).toBe(`${RELEASES_URL}/tag/v0.2.0`);
    expect(releasePage("../../otro")).toBe(RELEASES_URL);
  });
});
