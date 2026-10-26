// Biblioteca y monitor de previsualización con medios reales.

import { expect, test, type Page } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));

const SHOTS = resolve(__dirname, ".artifacts");
mkdirSync(SHOTS, { recursive: true });

const timecode = async (page: Page) => (await page.locator(".transport .tc").first().textContent())?.trim() ?? "";
const card = (page: Page, name: string) => page.locator(".card", { hasText: name });

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
});

test("la biblioteca muestra los medios con miniaturas y formas de onda reales", async ({ page }) => {
  await expect(page.locator(".content .card")).toHaveCount(4);
  // Miniaturas JPEG generadas por astra-core.
  const img = card(page, "Plano VP9.webm").locator("img");
  await expect(img).toBeVisible();
  await expect.poll(() => img.evaluate((el: HTMLImageElement) => el.naturalWidth)).toBeGreaterThan(0);
  // La forma de onda del WAV se dibuja (hay píxeles no transparentes).
  const painted = await card(page, "Tono.wav")
    .locator("canvas")
    .evaluate(async (c: HTMLCanvasElement) => {
      await new Promise((r) => setTimeout(r, 300));
      const d = c.getContext("2d")!.getImageData(0, 0, c.width, c.height).data;
      let n = 0;
      for (let i = 3; i < d.length; i += 4) if (d[i]! > 0) n++;
      return n;
    });
  expect(painted).toBeGreaterThan(100);
  await page.screenshot({ path: `${SHOTS}/biblioteca.png` });
});

test("buscar, filtrar por tipo y cambiar a lista", async ({ page }) => {
  await page.getByLabel("Buscar en la biblioteca").fill("vp9");
  await expect(page.locator(".content .card")).toHaveCount(2);
  await page.getByLabel("Buscar en la biblioteca").fill("");
  await page.locator(".chip", { hasText: "Audio" }).click();
  await expect(page.locator(".content .card")).toHaveCount(1);
  await page.locator(".chip", { hasText: "Todo" }).click();
  await page.getByRole("button", { name: "Lista" }).click();
  await expect(page.locator(".content .row")).toHaveCount(4);
});

test("el vídeo se reproduce, avanza fotograma a fotograma y respeta el código de tiempo", async ({ page }) => {
  await card(page, "Plano VP9.webm").click();
  const video = page.locator(".stage video");
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.readyState)).toBeGreaterThanOrEqual(2);
  await expect(page.locator(".monitor .head h2")).toHaveText("Plano VP9.webm");
  expect(await timecode(page)).toBe("00:00:00:00");
  await expect.poll(async () => (await page.locator(".tc-total").textContent())?.trim()).toBe("00:00:04:00");

  // Fotograma a fotograma con las flechas (exactamente 1 fotograma a 25 fps).
  // Con el foco en la biblioteca, «.» avanza un fotograma igualmente.
  await page.keyboard.press(".");
  await expect.poll(() => timecode(page)).toBe("00:00:00:01");
  await page.keyboard.press(",");
  await expect.poll(() => timecode(page)).toBe("00:00:00:00");
  // Al hacer clic en el monitor, las flechas mueven fotogramas.
  await page.locator(".monitor .head h2").click();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => timecode(page)).toBe("00:00:00:01");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => timecode(page)).toBe("00:00:00:03");
  await page.keyboard.press("ArrowLeft");
  await expect.poll(() => timecode(page)).toBe("00:00:00:02");
  // El vídeo está realmente en ese fotograma (centro del fotograma 2 = 0,1 s).
  const t = await video.evaluate((v: HTMLVideoElement) => v.currentTime);
  expect(t).toBeCloseTo(0.1, 2);

  // Espacio reproduce; el código de tiempo avanza; Espacio pausa.
  await page.keyboard.press("Space");
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => !v.paused)).toBe(true);
  // Con el equipo cargado (otras pruebas) puede tardar más: se espera a que avance.
  const position = async () => {
    const [, , s, f] = (await timecode(page)).split(":").map(Number);
    return s! * 25 + f!;
  };
  await expect.poll(position, { timeout: 10_000 }).toBeGreaterThan(10);
  await page.keyboard.press("Space");
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.paused)).toBe(true);

  // Inicio y Fin.
  await page.keyboard.press("Home");
  await expect.poll(() => timecode(page)).toBe("00:00:00:00");
  await page.screenshot({ path: `${SHOTS}/monitor-video.png` });
});

test("ajustar, rellenar y guías de zona segura siguen al encuadre", async ({ page }) => {
  await card(page, "Vertical VP9.webm").click();
  const video = page.locator(".stage video");
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.videoWidth)).toBe(360);
  const stage = (await page.locator(".stage-wrap > .stage").boundingBox())!;

  const fit = (await video.boundingBox())!;
  // Ajustar: el vídeo vertical ocupa toda la altura y conserva su proporción.
  expect(Math.abs(fit.height - stage.height)).toBeLessThan(2);
  expect(fit.width / fit.height).toBeCloseTo(360 / 640, 2);

  await page.getByRole("button", { name: "Rellenar" }).click();
  const fill = (await video.boundingBox())!;
  expect(Math.abs(fill.width - stage.width)).toBeLessThan(2);

  await page.getByRole("button", { name: "100 %" }).click();
  const actual = (await video.boundingBox())!;
  expect(Math.round(actual.width)).toBe(360);

  await page.getByRole("button", { name: "Ajustar" }).click();
  await page.getByRole("button", { name: "Guías de zona segura" }).click();
  const safe = (await page.locator(".safe").boundingBox())!;
  const v = (await video.boundingBox())!;
  expect(Math.abs(safe.x - v.x)).toBeLessThan(1);
  expect(Math.abs(safe.width - v.width)).toBeLessThan(1);
  await page.screenshot({ path: `${SHOTS}/monitor-guias.png` });
});

test("el audio muestra su forma de onda y se puede buscar haciendo clic", async ({ page }) => {
  await card(page, "Tono.wav").click();
  const audio = page.locator(".audio-view audio");
  await expect.poll(() => audio.evaluate((a: HTMLAudioElement) => a.readyState)).toBeGreaterThanOrEqual(1);
  const wave = page.locator(".audio-wave canvas");
  const box = (await wave.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect.poll(() => audio.evaluate((a: HTMLAudioElement) => a.currentTime)).toBeGreaterThan(1.3);
  expect(await audio.evaluate((a: HTMLAudioElement) => a.currentTime)).toBeLessThan(1.7);
  await page.screenshot({ path: `${SHOTS}/monitor-audio.png` });
});

test("el inspector muestra los metadatos analizados por FFprobe", async ({ page }) => {
  await card(page, "Plano VP9.webm").click();
  const inspector = page.locator(".inspector");
  await expect(inspector.locator(".head h2")).toHaveText("Medio");
  await expect(inspector).toContainText("640 × 360");
  await expect(inspector).toContainText("VP9");
  await expect(inspector).toContainText("Opus");
  await expect(inspector).toContainText("48 kHz");
  // Sin selección, el inspector muestra los ajustes del proyecto.
  await page.locator(".content").focus();
  await page.keyboard.press("Escape");
  await expect(inspector.locator(".head h2")).toHaveText("Proyecto");
  await expect(inspector).toContainText("Secuencia");
});

test("selección múltiple con Ctrl y Mayús y menú contextual", async ({ page }) => {
  await page.getByRole("button", { name: "Lista" }).click();
  const rows = page.locator(".content .row");
  await rows.nth(0).click();
  await rows.nth(2).click({ modifiers: ["Shift"] });
  await expect(page.locator(".content .row.selected")).toHaveCount(3);
  await rows.nth(1).click({ modifiers: ["Control"] });
  await expect(page.locator(".content .row.selected")).toHaveCount(2);
  await expect(page.locator(".inspector .head h2")).toHaveText("2 medios seleccionados");
  await rows.nth(0).click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: /Quitar 2 medios del proyecto/ })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
});
