import { describe, expect, it } from "vitest";
import { checkForUpdates, compareVersions, RELEASES_URL } from "./updates";

describe("compareVersions", () => {
  it("ordena por número, no alfabéticamente", () => {
    expect(compareVersions("0.10.0", "0.9.0")).toBeGreaterThan(0);
    expect(compareVersions("1.0.0", "1.0.0")).toBe(0);
    expect(compareVersions("v1.2", "1.2.0")).toBe(0);
    expect(compareVersions("1.2.3", "1.3.0")).toBeLessThan(0);
  });

  it("una preversión va antes que la versión final", () => {
    expect(compareVersions("1.0.0-beta.2", "1.0.0")).toBeLessThan(0);
    expect(compareVersions("1.0.0-beta.10", "1.0.0-beta.2")).toBeGreaterThan(0);
  });
});

function fakeFetch(status: number, body: unknown): typeof fetch {
  return (async () => new Response(JSON.stringify(body), { status })) as typeof fetch;
}

describe("checkForUpdates", () => {
  it("detecta una versión nueva", async () => {
    const r = await checkForUpdates("0.1.0", fakeFetch(200, { tag_name: "v0.2.0", html_url: `${RELEASES_URL}/tag/v0.2.0`, body: "Novedades" }));
    expect(r).toEqual({ kind: "available", current: "0.1.0", latest: "0.2.0", url: `${RELEASES_URL}/tag/v0.2.0`, notes: "Novedades" });
  });

  it("no abre enlaces ajenos al repositorio", async () => {
    const r = await checkForUpdates("0.1.0", fakeFetch(200, { tag_name: "v0.2.0", html_url: "https://ejemplo.com/malo" }));
    expect(r.kind === "available" && r.url).toBe(RELEASES_URL);
  });

  it("informa si ya está al día o si no hay versiones", async () => {
    expect((await checkForUpdates("0.2.0", fakeFetch(200, { tag_name: "v0.2.0" }))).kind).toBe("upToDate");
    expect((await checkForUpdates("0.2.0", fakeFetch(404, {}))).kind).toBe("noReleases");
    await expect(checkForUpdates("0.2.0", fakeFetch(500, {}))).rejects.toThrow("500");
  });
});
