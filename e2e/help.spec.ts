// Ayuda integrada: atajos de teclado (F1), primeros pasos y «Acerca de».

import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await page.goto("/e2e/harness.html");
  await expect(page.locator(".library h2")).toHaveText("Todos los medios");
});

test("F1 muestra los atajos y Escape los cierra", async ({ page }) => {
  await page.keyboard.press("F1");
  const dialog = page.getByRole("dialog", { name: "Atajos de teclado" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText("Dividir en el cabezal")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("primeros pasos recorre los cinco pasos", async ({ page }) => {
  await page.getByRole("button", { name: "Ayuda" }).click();
  await page.getByRole("menuitem", { name: "Primeros pasos" }).click();
  const dialog = page.getByRole("dialog", { name: "Primeros pasos" });
  await expect(dialog.getByText("Paso 1 de 5")).toBeVisible();
  for (let i = 0; i < 4; i++) await dialog.getByRole("button", { name: "Siguiente" }).click();
  await expect(dialog.getByText("Paso 5 de 5")).toBeVisible();
  await dialog.getByRole("button", { name: "Empezar a editar" }).click();
  await expect(dialog).toBeHidden();
});

test("acerca de muestra la versión y el botón de actualizaciones", async ({ page }) => {
  await page.getByRole("button", { name: "Ayuda" }).click();
  await page.getByRole("menuitem", { name: "Acerca de Astra" }).click();
  const dialog = page.getByRole("dialog", { name: "Preferencias" });
  await expect(dialog.getByText(/Astra Video Editor \d+\.\d+\.\d+/)).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Buscar actualizaciones" })).toBeEnabled();
  await expect(dialog.getByText("Astra solo se conecta a internet cuando pulsas este botón.")).toBeVisible();
});
