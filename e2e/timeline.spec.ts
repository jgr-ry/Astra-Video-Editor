// Línea de tiempo con el núcleo real: añadir, mover, recortar, dividir,
// deshacer, borrar con cierre de hueco y reproducir el programa.

import { expect, test, type Page } from "@playwright/test";
import type { ProjectSnapshot, Track } from "../src/lib/types";

const CORE = "http://127.0.0.1:1431";

async function coreSnapshot(): Promise<ProjectSnapshot> {
  const r = await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" });
  return (await r.json()) as ProjectSnapshot;
}

async function track(kind: "video" | "audio", index = 0): Promise<Track> {
  const s = await coreSnapshot();
  return s.project.timeline.tracks.filter((t) => t.kind === kind)[index]!;
}

const card = (page: Page, name: string) => page.locator(".card", { hasText: name });
const videoClips = (page: Page) => page.locator(".row.video .clip");
const audioClips = (page: Page) => page.locator(".row.audio .clip");

async function addWithPlus(page: Page, name: string) {
  const c = card(page, name);
  await c.hover();
  await c.locator(".add").click();
}

/** Píxeles por fotograma, medidos sobre un clip de duración conocida. */
async function pxPerFrame(page: Page, clipIndex = 0): Promise<number> {
  const v = await track("video");
  const box = (await videoClips(page).nth(clipIndex).boundingBox())!;
  return box.width / v.clips[clipIndex]!.duration;
}

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
  await expect(page.locator(".timeline .empty")).toBeVisible();
});

test("añadir con + coloca los clips seguidos y el monitor pasa a la línea de tiempo", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await expect(videoClips(page)).toHaveCount(1);
  await expect(page.locator(".monitor .mode button", { hasText: "Línea de tiempo" })).toHaveAttribute("aria-pressed", "true");

  await addWithPlus(page, "Vertical VP9.webm");
  await expect(videoClips(page)).toHaveCount(2);

  const v = await track("video");
  // 4 s y 2 s a 30 fps, uno detrás de otro.
  expect(v.clips.map((c) => [c.start, c.duration])).toEqual([
    [0, 120],
    [120, 60],
  ]);
  // El audio del WAV va a una pista de audio.
  await addWithPlus(page, "Tono.wav");
  await expect(audioClips(page)).toHaveCount(1);
  await expect(page.locator(".timeline .center .total")).toHaveText("/ 0:09");
});

test("el programa se reproduce con el reloj maestro y se detiene", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await expect(videoClips(page)).toHaveCount(2);
  await page.locator(".transport button[aria-label='Ir al inicio']").click();
  await expect(page.locator(".transport .tc").first()).toHaveText("00:00:00:00");

  await page.locator(".transport .play").click();
  await page.waitForTimeout(1500);
  const playing = page.locator(".program .clipbox.shown video");
  await expect(playing).toHaveCount(1);
  expect(await playing.evaluate((v: HTMLVideoElement) => !v.paused && v.currentTime > 0.5)).toBe(true);
  await page.locator(".transport .play").click();
  const tc = (await page.locator(".transport .tc").first().textContent())!.trim();
  expect(tc > "00:00:01:00").toBe(true);
  expect(await playing.evaluate((v: HTMLVideoElement) => v.paused)).toBe(true);

  // Pasado el corte, se muestra el segundo clip en su punto de entrada.
  await page.locator(".transport button[aria-label='Ir al final']").click();
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator(".program .clipbox.shown video")).toHaveCount(1);
  const src = await page.locator(".program .clipbox.shown video").getAttribute("src");
  expect(src).toContain("Vertical");
});

test("dividir en el cabezal, deshacer y rehacer", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await expect(videoClips(page)).toHaveCount(1);
  const ppf = await pxPerFrame(page);
  const ruler = (await page.locator(".ruler").boundingBox())!;
  await page.mouse.click(ruler.x + 45 * ppf + 0.5, ruler.y + ruler.height / 2);
  await expect(page.locator(".timeline .center .tc")).toHaveText("00:00:01:15");

  await page.locator(".timeline .toolbar .tool", { hasText: "Dividir" }).click();
  await expect(videoClips(page)).toHaveCount(2);
  expect((await track("video")).clips.map((c) => [c.start, c.duration])).toEqual([
    [0, 45],
    [45, 75],
  ]);

  await page.keyboard.press("Control+z");
  await expect(videoClips(page)).toHaveCount(1);
  await page.keyboard.press("Control+y");
  await expect(videoClips(page)).toHaveCount(2);
});

test("arrastrar desde la biblioteca y mover el clip con el ratón", async ({ page }) => {
  // Un primer clip fija la escala de la línea de tiempo.
  await addWithPlus(page, "Plano VP9.webm");
  await expect(videoClips(page)).toHaveCount(1);
  const ppf = await pxPerFrame(page);

  const lane = (await page.locator(".row.audio .lane").first().boundingBox())!;
  const from = (await card(page, "Tono.wav").locator(".thumb").boundingBox())!;
  await page.mouse.move(from.x + 20, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 40, { steps: 4 });
  await page.mouse.move(lane.x + 30 * ppf, lane.y + lane.height / 2, { steps: 12 });
  await expect(page.locator(".ghost.drop")).toHaveCount(1);
  await page.mouse.up();
  await expect(audioClips(page)).toHaveCount(1);
  let a = await track("audio");
  expect(Math.abs(a.clips[0]!.start - 30)).toBeLessThanOrEqual(2);

  // Moverlo 30 fotogramas a la derecha (sin imán para no engancharse a bordes).
  await page.locator(".timeline button[aria-label='Imán']").click();
  const clip = (await audioClips(page).first().boundingBox())!;
  await page.mouse.move(clip.x + clip.width / 2, clip.y + clip.height / 2);
  await page.mouse.down();
  await page.mouse.move(clip.x + clip.width / 2 + 30 * ppf, clip.y + clip.height / 2, { steps: 10 });
  await page.mouse.up();
  await expect.poll(async () => (await track("audio")).clips[0]!.start).toBeGreaterThan(50);
  a = await track("audio");
  expect(Math.abs(a.clips[0]!.start - 60)).toBeLessThanOrEqual(2);
});

test("recortar un borde y borrar con cierre de hueco", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await expect(videoClips(page)).toHaveCount(2);
  await page.locator(".timeline button[aria-label='Imán']").click();
  const ppf = await pxPerFrame(page);

  // Recortar 30 fotogramas del final del primer clip.
  const first = videoClips(page).first();
  const box = (await first.boundingBox())!;
  const handle = (await first.locator(".handle.right").boundingBox())!;
  await page.mouse.move(handle.x + handle.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(handle.x + handle.width / 2 - 30 * ppf, box.y + box.height / 2, { steps: 10 });
  await page.mouse.up();
  await expect.poll(async () => (await track("video")).clips[0]!.duration).toBeLessThan(100);
  const v = await track("video");
  expect(Math.abs(v.clips[0]!.duration - 90)).toBeLessThanOrEqual(1);
  expect(v.clips[1]!.start).toBe(120);

  // Eliminar el primero cerrando su hueco: el segundo avanza lo que ocupaba
  // (90 fotogramas) y se conserva el espacio que ya había entre ambos.
  await first.click();
  await page.keyboard.press("Shift+Delete");
  await expect(videoClips(page)).toHaveCount(1);
  expect((await track("video")).clips[0]!.start).toBe(30);
});

test("el inspector del clip cambia el volumen y separa el audio", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await expect(videoClips(page)).toHaveCount(1);
  await videoClips(page).first().click();
  const inspector = page.locator(".inspector");
  await expect(inspector.locator(".head h2")).toHaveText("Clip");
  await inspector.getByRole("tab", { name: "Audio" }).click();
  await inspector.getByRole("button", { name: "+6 dB" }).click();
  await expect(inspector.locator("input.db")).toHaveValue("+6 dB");
  expect((await track("video")).clips[0]!.volume).toBeCloseTo(Math.pow(10, 6 / 20), 3);

  await inspector.getByRole("button", { name: "Separar audio" }).click();
  await expect(audioClips(page)).toHaveCount(1);
  const s = await coreSnapshot();
  const [video] = s.project.timeline.tracks.filter((t) => t.kind === "video")[0]!.clips;
  const [audio] = s.project.timeline.tracks.filter((t) => t.kind === "audio")[0]!.clips;
  expect(video!.audioDetached).toBe(true);
  expect(audio!.linkId).toBe(video!.linkId);
  // Al seleccionar un medio de la biblioteca, el inspector vuelve a él.
  await card(page, "Imagen.png").click();
  await expect(inspector.locator(".head h2")).toHaveText("Medio");
});
