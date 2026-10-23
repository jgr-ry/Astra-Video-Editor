// Funciones avanzadas con el núcleo real: congelar fotograma, máscaras,
// normalizar volumen y quitar silencios desde el inspector.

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
