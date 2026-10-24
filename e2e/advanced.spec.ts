// Funciones avanzadas con el núcleo real: congelar fotograma, máscaras,
// normalizar volumen, quitar silencios, invertir y reducir ruido.

import { expect, test, type Page } from "@playwright/test";
import type { ProjectSnapshot, Track } from "../src/lib/types";

const CORE = "http://127.0.0.1:1431";
async function tracks(kind: "video" | "audio"): Promise<Track[]> {
  const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
  return s.project.timeline.tracks.filter((t) => t.kind === kind);
}

const card = (page: Page, name: string) => page.locator(".card", { hasText: name });
async function addWithPlus(page: Page, name: string) {
  const c = card(page, name);
  await c.hover();
  await c.locator(".add").click();
}
async function seekTo(page: Page, xFraction: number, clip = page.locator(".row.video .clip").first()) {
  const c = (await clip.boundingBox())!;
  const r = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(c.x + c.width * xFraction, r.y + r.height / 2);
}

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
});

test("congelar fotograma y máscara en elipse", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await seekTo(page, 0.5);
  await page.locator(".row.video .clip").first().click();
  const inspector = page.locator(".inspector");
  await inspector.getByRole("button", { name: "Congelar fotograma" }).click();
  await expect.poll(async () => (await tracks("video"))[0]!.clips.length).toBe(3);
  const frozen = (await tracks("video"))[0]!.clips[1]!;
  expect(frozen.freeze).toBe(true);
  expect(frozen.duration).toBe(60);
  await expect(page.locator(".row.video .clip").nth(1).locator("svg.lucide-snowflake")).toHaveCount(1);

  // Máscara en elipse sobre el primer clip.
  await page.locator(".row.video .clip").first().click();
  await seekTo(page, 0.5);
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  await inspector.getByRole("button", { name: "Elipse" }).click();
  await expect.poll(async () => (await tracks("video"))[0]!.clips[0]!.look?.mask?.shape).toBe("ellipse");
  // La capa se vuelve a pintar tras recibir la instantánea del núcleo: se espera a la máscara.
  await expect
    .poll(() => page.locator(".program .clipbox.shown .layer").first().evaluate((el) => getComputedStyle(el).maskImage || getComputedStyle(el).webkitMaskImage))
    .toContain("data:image/png");
});

test("normalizar volumen y quitar silencios desde el inspector", async ({ page }) => {
  await addWithPlus(page, "Tono.wav");
  await page.locator(".row.audio .clip").first().click();
  const inspector = page.locator(".inspector");
  await inspector.locator("select[aria-label='Sonoridad objetivo']").selectOption("-23");
  await inspector.getByRole("button", { name: "Normalizar" }).click();
  await expect.poll(async () => (await tracks("audio"))[0]!.clips[0]!.volume, { timeout: 20_000 }).toBeLessThan(0.6);
  await expect(page.locator(".toast", { hasText: "Volumen normalizado" })).toBeVisible();
  // El tono no tiene pausas: se avisa en lugar de cortar nada.
  await inspector.getByRole("button", { name: "Quitar silencios" }).click();
  await expect(page.locator(".toast", { hasText: "No se encontraron silencios" })).toBeVisible({ timeout: 20_000 });
  expect((await tracks("audio"))[0]!.clips.length).toBe(1);
});

test("invertir un clip y reducir el ruido, sin tocar los originales", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const video = page.locator(".row.video .clip").first();
  await video.click();
  const inspector = page.locator(".inspector");
  const original = (await tracks("video"))[0]!.clips[0]!;
  await inspector.getByRole("button", { name: "Invertir" }).click();
  // El clip pasa a usar una copia invertida, que aparece en la biblioteca.
  await expect
    .poll(async () => {
      const c = (await tracks("video"))[0]!.clips[0]!;
      return c.source.type === "media" && original.source.type === "media" && c.source.mediaId !== original.source.mediaId;
    }, { timeout: 30_000 })
    .toBe(true);
  await expect(page.locator(".library .card", { hasText: "Plano VP9 (invertido).mov" })).toBeVisible();
  const c = (await tracks("video"))[0]!.clips[0]!;
  expect([c.start, c.duration]).toEqual([original.start, original.duration]);
  // Deshacer vuelve al original.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => JSON.stringify((await tracks("video"))[0]!.clips[0]!.source)).toBe(JSON.stringify(original.source));

  // Reducir ruido desde el menú del clip: el sonido se separa y usa una copia limpia.
  await video.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Reducir ruido" }).hover();
  await page.getByRole("menuitem", { name: "Fuerte" }).click();
  await expect.poll(async () => (await tracks("audio"))[0]!.clips.length, { timeout: 30_000 }).toBe(1);
  const v = (await tracks("video"))[0]!.clips[0]!;
  expect(v.audioDetached).toBe(true);
  expect(JSON.stringify(v.source)).toBe(JSON.stringify(original.source));
  await expect(page.locator(".library .card", { hasText: "Plano VP9 (sin ruido).wav" })).toBeVisible();
});

test("fundido cruzado entre dos clips de audio", async ({ page }) => {
  await addWithPlus(page, "Tono.wav");
  await addWithPlus(page, "Tono.wav");
  const clips = page.locator(".row.audio .clip");
  await expect(clips).toHaveCount(2);
  await clips.first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Fundido cruzado con el siguiente" }).click();
  await expect.poll(async () => (await tracks("audio"))[0]!.transitions?.[0]?.kind).toBe("dissolve");
  const badge = page.locator(".row.audio .transition");
  await expect(badge).toHaveAttribute("aria-label", "Transición: Fundido cruzado");
  await badge.click();
  // El inspector solo ofrece la duración (no hay tipos de transición para el sonido).
  const inspector = page.locator(".inspector");
  await expect(inspector.getByText("Fundido cruzado de potencia constante")).toBeVisible();
  await expect(inspector.locator(".kind")).toHaveCount(0);
});
