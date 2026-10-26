// Diálogo de exportación con el núcleo real: comprobación previa, exportación
// con progreso y archivo resultante válido.

import { expect, test, type Page } from "@playwright/test";
import { existsSync, statSync } from "node:fs";
import { spawnSync } from "node:child_process";

const card = (page: Page, name: string) => page.locator(".card", { hasText: name });

async function addWithPlus(page: Page, name: string) {
  const c = card(page, name);
  await c.hover();
  await c.locator(".add").click();
}

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
});

test("con la línea de tiempo vacía explica por qué no se puede exportar", async ({ page }) => {
  await page.locator(".titlebar .export").click();
  const dialog = page.getByRole("dialog", { name: "Exportar" });
  await expect(dialog).toBeVisible();
  await expect(dialog.locator(".error")).toContainText("vacía");
  await expect(dialog.getByRole("button", { name: "Exportar" })).toBeDisabled();
});

test("exporta un MP4 de la secuencia con progreso real", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await expect(page.locator(".row.video .clip")).toHaveCount(2);

  await page.keyboard.press("Control+e");
  const dialog = page.getByRole("dialog", { name: "Exportar" });
  await expect(dialog.locator(".format.on")).toContainText("MP4 (H.264)");
  await dialog.locator("input[aria-label='Nombre del archivo']").fill("Prueba e2e");
  await dialog.locator("select").selectOption({ label: "640 × 360" });
  await dialog.getByRole("button", { name: "Archivo pequeño" }).click();
  // 4 s + 2 s.
  await expect(dialog.locator(".summary")).toContainText("0:06");
  await expect(dialog.locator(".summary")).toContainText("Tamaño estimado");

  await dialog.getByRole("button", { name: "Exportar" }).click();
  const done = page.getByRole("dialog", { name: "Exportación terminada" });
  await expect(done).toBeVisible({ timeout: 60_000 });
  const path = (await done.locator(".file").getAttribute("title"))!;
  expect(path.endsWith("Prueba e2e.mp4")).toBe(true);
  expect(existsSync(path) && statSync(path).size > 10_000).toBe(true);

  const probe = spawnSync("ffprobe", ["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,nb_frames", "-of", "csv=p=0", path]);
  expect(probe.stdout.toString().trim()).toBe("640,360,180");
});

test("los destinos dejan listos formato, resolución y calidad", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.keyboard.press("Control+e");
  const dialog = page.getByRole("dialog", { name: "Exportar" });
  await dialog.getByRole("button", { name: "WhatsApp o correo" }).click();
  await expect(dialog.getByRole("button", { name: "WhatsApp o correo" })).toHaveAttribute("aria-pressed", "true");
  await expect(dialog.locator(".format.on")).toContainText("MP4 (H.264)");
  await expect(dialog.locator("select")).toHaveValue("1280x720");
  await expect(dialog.getByRole("button", { name: "Archivo pequeño" })).toHaveAttribute("aria-pressed", "true");
  await dialog.getByRole("button", { name: "Solo audio" }).click();
  await expect(dialog.locator(".format.on")).toContainText("MP3");
  await page.screenshot({ path: "e2e/.artifacts/export-presets.png" });
});
