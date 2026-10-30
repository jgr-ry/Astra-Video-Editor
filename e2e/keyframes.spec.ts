// Fotogramas clave desde el inspector y correcciones de la revisión de la fase 7:
// buscar durante la reproducción y cancelar un arrastre con Escape.

import { expect, test, type Page } from "@playwright/test";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { ProjectSnapshot, Track } from "../src/lib/types";

const CORE = "http://127.0.0.1:1431";
const SHOTS = resolve(dirname(fileURLToPath(import.meta.url)), ".artifacts");

async function videoTrack(): Promise<Track> {
  const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
  return s.project.timeline.tracks.find((t) => t.kind === "video")!;
}

async function addWithPlus(page: Page, name: string) {
  const c = page.locator(".card", { hasText: name });
  await c.hover();
  await c.locator(".add").click();
}

/** Lleva el cabezal a una fracción del primer clip haciendo clic en la regla. */
async function seekTo(page: Page, fraction: number) {
  const c = (await page.locator(".row.video .clip").first().boundingBox())!;
  const r = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(c.x + c.width * fraction, r.y + r.height / 2);
}

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
});

test("animar la posición con fotogramas clave desde el inspector", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.locator(".row.video .clip").first().click();
  await seekTo(page, 0.02);
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  const posX = inspector.locator(".slider-field", { hasText: "Posición X" });
  // Primer rombo: activa la animación con un fotograma clave en el cabezal.
  await posX.locator(".key").click();
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.keyframes?.x?.length).toBe(1);
  await expect(posX.locator(".key")).toHaveAttribute("aria-pressed", "true");
  // Más adelante, cambiar el valor crea un segundo fotograma clave (no cambia el valor fijo).
  await seekTo(page, 0.8);
  await expect(posX.locator(".key")).toHaveAttribute("aria-pressed", "false");
  const value = posX.locator("input.value");
  await value.click();
  await value.fill("40");
  await value.press("Enter");
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.keyframes?.x?.map((k) => +k.value.toFixed(3))).toEqual([0, 0.4]);
  expect((await videoTrack()).clips[0]!.look?.transform?.x ?? 0).toBe(0);
  // Las marcas aparecen sobre el clip y el monitor interpola entre ellas.
  await expect(page.locator(".row.video .clip .kf")).toHaveCount(2);
  await seekTo(page, 0.41);
  await expect(posX.locator("input.value")).not.toHaveValue("0 %");
  await expect(posX.locator("input.value")).not.toHaveValue("40 %");
  await page.screenshot({ path: resolve(SHOTS, "keyframes.png") });
  // Navegar al fotograma clave anterior y quitarlo deja la animación con uno solo.
  await inspector.getByRole("button", { name: "Fotograma clave anterior" }).click();
  await expect(posX.locator(".key")).toHaveAttribute("aria-pressed", "true");
  await posX.locator(".key").click();
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.keyframes?.x?.length).toBe(1);
});

test("buscar durante la reproducción continúa desde el punto elegido", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await seekTo(page, 0.05);
  await page.keyboard.press("Space");
  await page.waitForTimeout(300);
  // Clic en la regla al 85 % mientras reproduce: el cabezal no debe volver atrás.
  await seekTo(page, 0.85);
  await page.waitForTimeout(200);
  const head = (await page.locator(".timeline .playhead").boundingBox())!;
  const clip = (await page.locator(".row.video .clip").first().boundingBox())!;
  expect(head.x).toBeGreaterThan(clip.x + clip.width * 0.8);
  await page.keyboard.press("Space");
});

test("Escape cancela el arrastre de un clip", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  const second = (await page.locator(".row.video .clip").nth(1).boundingBox())!;
  await page.mouse.move(second.x + second.width / 2, second.y + second.height / 2);
  await page.mouse.down();
  await page.mouse.move(second.x + second.width / 2 + 120, second.y + second.height / 2, { steps: 8 });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  const v = await videoTrack();
  expect(v.clips.map((c) => c.start)).toEqual([0, 120]);
});

test("modo de fusión y clave de color en el monitor", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.locator(".row.video .clip").first().click();
  await seekTo(page, 0.5);
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  await inspector.getByRole("combobox", { name: "Modo de fusión" }).selectOption("multiply");
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.blend).toBe("multiply");
  await expect(page.locator(".program .clipbox.shown")).toHaveCSS("mix-blend-mode", "multiply");
  await inspector.getByRole("checkbox", { name: "Quitar un fondo de color (croma)" }).check();
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.chroma?.color).toBe("#00ff00");
  // El vídeo se dibuja en un lienzo WebGL con la clave aplicada.
  await expect(page.locator(".program .clipbox.shown canvas.chroma")).toHaveCount(1);
  await inspector.getByRole("button", { name: "Azul" }).click();
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.chroma?.color).toBe("#0047bb");
  await page.screenshot({ path: resolve(SHOTS, "chroma.png") });
  await inspector.getByRole("checkbox", { name: "Quitar un fondo de color (croma)" }).uncheck();
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.chroma ?? null).toBeNull();
  await expect(page.locator(".program canvas.chroma")).toHaveCount(0);
});

test("solo y volumen de pista", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const header = page.locator(".header.audio").first();
  await header.getByRole("button", { name: "Solo de la pista" }).click();
  const snapshot = async () => (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
  await expect.poll(async () => (await snapshot()).project.timeline.tracks.find((t) => t.kind === "audio")!.solo).toBe(true);
  await header.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Volumen de la pista" }).hover();
  // Ir en diagonal hasta el submenú pasa por otra opción: el submenú no debe cerrarse.
  await page.getByRole("menuitem", { name: "−6 dB" }).click();
  await expect.poll(async () => (await snapshot()).project.timeline.tracks.find((t) => t.kind === "audio")!.volume).toBeCloseTo(0.501, 2);
  await expect(header.locator(".gain")).toHaveText("−6 dB");
});

test("recortar los bordes del clip", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.locator(".row.video .clip").first().click();
  await seekTo(page, 0.5);
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  const left = inspector.locator(".slider-field", { hasText: "Izquierda" }).locator("input.value");
  await left.click();
  await left.fill("25");
  await left.press("Enter");
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.crop?.left).toBeCloseTo(0.25, 5);
  await expect(page.locator(".program .clipbox.shown .cropbox")).toHaveCSS("clip-path", "inset(0% 0% 0% 25%)");
});

test("ecualizador del clip", async ({ page }) => {
  await addWithPlus(page, "Tono.wav");
  await page.locator(".row.audio .clip").first().click();
  // Un clip de audio no tiene pestañas: el inspector muestra directamente el sonido.
  const inspector = page.locator(".inspector");
  await inspector.getByRole("radio", { name: "Mejorar voz" }).click();
  const audioClip = async () => {
    const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
    return s.project.timeline.tracks.find((t) => t.kind === "audio")!.clips[0]!;
  };
  await expect.poll(async () => (await audioClip()).eq).toBe("voice");
  await expect(inspector.getByRole("radio", { name: "Mejorar voz" })).toHaveAttribute("aria-checked", "true");
  await inspector.getByRole("radio", { name: "Sin ecualizar" }).click();
  await expect.poll(async () => (await audioClip()).eq ?? "none").toBe("none");
});

test("efectos de voz del clip", async ({ page }) => {
  await addWithPlus(page, "Tono.wav");
  await page.locator(".row.audio .clip").first().click();
  const inspector = page.locator(".inspector");
  const audioClip = async () => {
    const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
    return s.project.timeline.tracks.find((t) => t.kind === "audio")!.clips[0]!;
  };
  await inspector.getByRole("radio", { name: "Sala grande" }).click();
  await expect.poll(async () => (await audioClip()).voice).toBe("hall");
  await expect(inspector.getByRole("radio", { name: "Sala grande" })).toHaveAttribute("aria-checked", "true");
  await inspector.getByRole("radio", { name: "Eco" }).click();
  await expect.poll(async () => (await audioClip()).voice).toBe("echo");
  await inspector.getByRole("radio", { name: "Sin efecto" }).click();
  await expect.poll(async () => (await audioClip()).voice ?? "none").toBe("none");
});

test("bajar la música con la voz", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  // El tono, al principio (con + se añade en el cabezal, que queda al final del vídeo).
  await seekTo(page, 0);
  await addWithPlus(page, "Tono.wav");
  await expect.poll(async () => {
    const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
    return s.project.timeline.tracks.find((t) => t.kind === "audio")!.clips[0]?.start;
  }).toBe(0);
  // El tono (la «música») está en una pista de audio; el vídeo trae su propio sonido.
  const tono = page.locator(".row.audio .clip").last();
  await tono.click();
  await page.locator(".inspector").getByRole("button", { name: "Bajar con la voz" }).click();
  const audioClips = async () => {
    const s = (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
    return s.project.timeline.tracks.filter((t) => t.kind === "audio").flatMap((t) => t.clips);
  };
  await expect.poll(async () => (await audioClips()).some((c) => (c.look?.keyframes?.volume?.length ?? 0) > 0), { timeout: 20_000 }).toBe(true);
});

/** Brillo medio (0–255) de un elemento en pantalla, decodificando su captura en la página. */
async function meanOf(page: Page, selector: string): Promise<number> {
  const png = (await page.locator(selector).screenshot()).toString("base64");
  return page.evaluate(async (b64) => {
    const bmp = await createImageBitmap(await (await fetch(`data:image/png;base64,${b64}`)).blob());
    const c = new OffscreenCanvas(bmp.width, bmp.height);
    const ctx = c.getContext("2d")!;
    ctx.drawImage(bmp, 0, 0);
    const d = ctx.getImageData(0, 0, bmp.width, bmp.height).data;
    let sum = 0;
    for (let i = 0; i < d.length; i += 4) sum += (d[i]! + d[i + 1]! + d[i + 2]!) / 3;
    return sum / (d.length / 4);
  }, png);
}

test("LUT 3D importada desde el inspector de color", async ({ page }) => {
  // Una LUT que invierte los colores: la media de la imagen pasa a ser 255 − media.
  const dir = mkdtempSync(join(tmpdir(), "astra-lut-"));
  const cube = join(dir, "Invertir.cube");
  writeFileSync(cube, "LUT_3D_SIZE 2\n1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n");
  await addWithPlus(page, "Imagen.png");
  await page.locator(".row.video .clip").first().click();
  await seekTo(page, 0.5);
  const before = await meanOf(page, ".program .clipbox.shown img");
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Color" }).click();
  await page.evaluate((p) => (window.__harnessDialog = p), cube);
  await inspector.getByRole("combobox", { name: "LUT" }).selectOption("__import");
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.lut?.intensity).toBe(1);
  await expect(inspector.getByRole("combobox", { name: "LUT" }).locator("option", { hasText: "Invertir" })).toHaveCount(1);
  // La imagen se dibuja con WebGL y la LUT aplicada.
  const canvas = ".program .clipbox.shown canvas.chroma";
  await expect(page.locator(canvas)).toHaveCount(1);
  await expect.poll(async () => Math.abs((await meanOf(page, canvas)) - (255 - before)), { timeout: 5000 }).toBeLessThan(6);
  await page.screenshot({ path: resolve(SHOTS, "lut.png") });
  // Sin LUT, vuelve la imagen normal.
  await inspector.getByRole("combobox", { name: "LUT" }).selectOption("");
  await expect.poll(async () => (await videoTrack()).clips[0]!.look?.lut ?? null).toBeNull();
  await expect(page.locator(canvas)).toHaveCount(0);
});
