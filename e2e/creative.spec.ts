// Herramientas creativas con el núcleo real: títulos, transiciones, filtros,
// transformación en el monitor, velocidad y su exportación.

import { expect, test, type Page } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { ProjectSnapshot, Track } from "../src/lib/types";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SHOTS = resolve(__dirname, ".artifacts");
mkdirSync(SHOTS, { recursive: true });
const CORE = "http://127.0.0.1:1431";

async function snapshot(): Promise<ProjectSnapshot> {
  return (await (await fetch(`${CORE}/invoke/project_snapshot`, { method: "POST", body: "{}" })).json()) as ProjectSnapshot;
}
const videoTracks = async (): Promise<Track[]> => (await snapshot()).project.timeline.tracks.filter((t) => t.kind === "video");

const card = (page: Page, name: string) => page.locator(".card", { hasText: name });

/** Lleva el cabezal al centro de un clip de la línea de tiempo. */
async function seekInto(page: Page, clip: ReturnType<Page["locator"]>) {
  const c = (await clip.boundingBox())!;
  const r = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(c.x + c.width / 2, r.y + r.height / 2);
}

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

test("añadir un título, editar su texto y verlo en el monitor", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.getByRole("tab", { name: "Títulos" }).click();
  const preset = page.locator(".titles .card", { hasText: "Elegante" });
  await expect(preset.locator("img.t")).toBeVisible();
  // Todas las plantillas muestran su texto rasterizado por el núcleo.
  await expect(page.locator(".titles img.t")).toHaveCount(10);
  await preset.hover();
  await preset.locator(".add").click();
  // El texto va a una pista nueva por encima del vídeo.
  await expect.poll(async () => (await videoTracks()).length).toBe(2);
  await expect(page.locator(".row.video .clip.text")).toHaveCount(1);
  const inspector = page.locator(".inspector");
  await expect(inspector.getByRole("tab", { name: "Texto" })).toHaveAttribute("aria-selected", "true");
  const area = inspector.locator("textarea");
  await area.fill("Hola Lisboa");
  await area.blur();
  await expect.poll(async () => {
    const t = (await videoTracks())[1]!.clips[0]!;
    return t.source.type === "text" ? t.source.text.content : "";
  }).toBe("Hola Lisboa");
  // La imagen del texto (rasterizada por el núcleo) se muestra en el programa.
  await seekInto(page, page.locator(".row.video .clip.text"));
  await expect(page.locator(".program .clipbox.shown img")).toHaveCount(1);
  await page.screenshot({ path: resolve(SHOTS, "creative-title.png") });
});

test("transición arrastrada al corte y editada en el inspector", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await page.getByRole("tab", { name: "Transiciones" }).click();
  const dissolve = page.locator(".transitions .card", { hasText: "Fundido encadenado" });
  await dissolve.scrollIntoViewIfNeeded();
  const from = (await dissolve.boundingBox())!;
  const clips = page.locator(".row.video .clip");
  const second = (await clips.nth(1).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + 40);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 40, { steps: 3 });
  await page.mouse.move(second.x + 2, second.y + second.height / 2, { steps: 12 });
  await expect(page.locator(".cut-target")).toHaveCount(1);
  await page.mouse.up();
  await expect(page.locator(".timeline .transition")).toHaveCount(1);
  const tr = (await videoTracks())[0]!.transitions![0]!;
  expect(tr.kind).toBe("dissolve");
  expect(tr.frames).toBe(30);
  // Seleccionarla y cambiar el tipo.
  await page.locator(".timeline .transition").click();
  await expect(page.locator(".inspector .head h2")).toHaveText("Transición");
  await page.locator(".transition-inspector .kind", { hasText: "Fundido a negro" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.transitions![0]!.kind).toBe("dipToBlack");
  // En pleno corte, el monitor muestra el fundido a negro por encima.
  await page.locator(".timeline .ruler").click({ position: { x: Math.round(second.x - (await page.locator(".timeline .ruler").boundingBox())!.x) + 1, y: 10 } });
  await expect(page.locator(".program .dip")).toHaveCount(1);
  await page.screenshot({ path: resolve(SHOTS, "creative-transition.png") });
  await page.keyboard.press("Delete");
  await expect(page.locator(".timeline .transition")).toHaveCount(0);
});

test("filtros, transformación en el monitor y velocidad", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await seekInto(page, page.locator(".row.video .clip").first());
  await page.locator(".row.video .clip").first().click();
  await page.getByRole("tab", { name: "Efectos" }).click();
  await page.locator(".effects .card", { hasText: "Blanco y negro" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.color?.saturation).toBe(0);
  // Se aplica un filtro SVG al vídeo del programa.
  await expect(page.locator(".program filter feColorMatrix")).toHaveCount(1);

  // Arrastrar en el monitor mueve el clip.
  const box = (await page.locator(".program .overlay").boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + box.width / 4, box.y + box.height / 2, { steps: 8 });
  await page.mouse.up();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.transform?.x ?? 0).toBeGreaterThan(0.2);

  // Velocidad 2×: la duración pasa a la mitad.
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  await inspector.locator(".speeds button", { hasText: "2×" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.duration).toBe(60);
  await expect(page.locator(".timeline .center .total")).toHaveText("/ 0:02");
  await page.screenshot({ path: resolve(SHOTS, "creative-effects.png") });
});

test("curvas de velocidad: elegir una, verla y quitarla", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const clip = page.locator(".row.video .clip").first();
  await clip.click();
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  await expect(inspector.locator(".curves .curve")).toHaveCount(8);
  await inspector.locator(".curves .curve", { hasText: "Bala" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.speedCurve?.preset).toBe("bullet");
  // La duración no cambia (la media sigue siendo la misma) y el clip lleva su icono.
  expect((await videoTracks())[0]!.clips[0]!.duration).toBe(120);
  await expect(clip.locator('[aria-label="Curva de velocidad"]')).toBeVisible();
  await expect(inspector.locator(".curve-now svg")).toBeVisible();
  await expect(inspector.locator(".curve-now .hint")).toContainText("El tono sube y baja");
  // En el centro va casi parado: el vídeo del programa se reproduce muy despacio.
  await seekInto(page, clip);
  const video = page.locator(".program video").first();
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.playbackRate)).toBeLessThan(0.5);
  expect(await video.evaluate((v: HTMLVideoElement) => v.preservesPitch)).toBe(false);
  await page.screenshot({ path: resolve(SHOTS, "speed-curve.png") });
  await inspector.getByRole("button", { name: "Quitar" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.speedCurve ?? null).toBeNull();
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.playbackRate)).toBe(1);
});

test("ruedas de color: teñir las sombras y restablecer", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const clip = page.locator(".row.video .clip").first();
  await seekInto(page, clip);
  await clip.click();
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Color" }).click();
  const shadows = inspector.getByRole("slider", { name: "Sombras: color" });
  await shadows.scrollIntoViewIfNeeded();
  const b = (await shadows.boundingBox())!;
  // Del centro hacia arriba (rojo).
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, b.y + b.height * 0.1, { steps: 6 });
  await page.mouse.up();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.color?.wheels?.lift[0] ?? 0).toBeGreaterThan(0.08);
  const lift = (await videoTracks())[0]!.clips[0]!.look!.color!.wheels!.lift;
  expect(lift[1]).toBeLessThan(0);
  expect(Math.abs(lift[0] + lift[1] + lift[2])).toBeLessThan(1e-3);
  // El monitor aplica la misma tabla por canal que la exportación.
  await expect(page.locator(".program filter feComponentTransfer")).toHaveCount(1);
  await expect(page.locator(".program filter feFuncR")).toHaveAttribute("type", "table");
  await page.screenshot({ path: resolve(SHOTS, "color-wheels.png") });
  await inspector.getByRole("button", { name: "Restablecer ruedas de color" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.color?.wheels ?? null).toBeNull();
  await expect(page.locator(".program filter feComponentTransfer")).toHaveCount(0);
});

test("efectos de vídeo: aplicar desde el panel y ajustarlos en el inspector", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const clip = page.locator(".row.video .clip").first();
  await seekInto(page, clip);
  await clip.click();
  await page.getByRole("tab", { name: "Efectos" }).click();
  const card = page.getByRole("button", { name: "Efectos de vídeo: Fallo digital" });
  await card.scrollIntoViewIfNeeded();
  await card.click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.effect?.kind).toBe("glitch");
  const inspector = page.locator(".inspector");
  await inspector.getByRole("tab", { name: "Vídeo" }).click();
  const select = inspector.getByRole("combobox", { name: "Efecto de vídeo" });
  await select.scrollIntoViewIfNeeded();
  await expect(select).toHaveValue("glitch");
  await select.selectOption("swing");
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.effect?.kind).toBe("swing");
  expect((await videoTracks())[0]!.clips[0]!.look?.effect?.intensity).toBeCloseTo(0.8, 6);
  await page.screenshot({ path: resolve(SHOTS, "clip-effects.png") });
  await select.selectOption("");
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.effect ?? null).toBeNull();
});

test("pasar por un filtro lo muestra en el monitor sin aplicarlo", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  const clip = page.locator(".row.video .clip").first();
  await seekInto(page, clip);
  await clip.click();
  await page.getByRole("tab", { name: "Efectos" }).click();
  const card = page.locator(".effects .card", { hasText: "Noir" });
  await card.hover();
  await expect(page.locator(".program filter feColorMatrix")).toHaveCount(1);
  expect((await videoTracks())[0]!.clips[0]!.look?.color).toBeUndefined();
  // Al salir, el monitor vuelve a como estaba.
  await page.locator(".effects .intro").hover();
  await expect(page.locator(".program filter feColorMatrix")).toHaveCount(0);
  // La vista previa grande muestra lo último señalado.
  await expect(page.locator(".hero .title")).toHaveText("Noir");
});

test("transiciones con forma y desenfoque en el monitor", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await page.getByRole("tab", { name: "Transiciones" }).click();
  await expect(page.locator(".transitions .card")).toHaveCount(59);
  await page.screenshot({ path: resolve(SHOTS, "transitions-browser.png") });
  const clock = page.locator(".transitions .card", { hasText: "Reloj" });
  await clock.scrollIntoViewIfNeeded();
  const from = (await clock.boundingBox())!;
  const second = (await page.locator(".row.video .clip").nth(1).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + 40);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 40, { steps: 3 });
  await page.mouse.move(second.x + 2, second.y + second.height / 2, { steps: 12 });
  await page.mouse.up();
  await expect.poll(async () => (await videoTracks())[0]!.transitions?.[0]?.kind).toBe("clockWipe");
  // Un poco después del corte: el reloj recorta el entrante con un <clipPath> SVG.
  const ruler = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(second.x + 6, ruler.y + ruler.height / 2);
  await expect(page.locator(".program clipPath path")).toHaveCount(1);
  await page.screenshot({ path: resolve(SHOTS, "transition-clock.png") });
  // Cambiada a zoom cruzado, el monitor aplica desenfoque a ambos lados.
  await page.locator(".timeline .transition").click();
  await page.locator(".transition-inspector .kind", { hasText: "Zoom cruzado" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.transitions![0]!.kind).toBe("crossZoom");
  await expect(page.locator(".program filter feGaussianBlur")).toHaveCount(2);
});

test("un título que aparece letra a letra", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.getByRole("tab", { name: "Títulos" }).click();
  const preset = page.locator(".titles .card", { hasText: "Máquina de escribir" });
  await preset.hover();
  await preset.locator(".add").click();
  await expect(page.locator(".row.video .clip.text")).toHaveCount(1);
  const t = (await videoTracks())[1]!.clips[0]!;
  expect(t.source.type === "text" && t.source.text.reveal?.kind).toBe("typewriter");
  // Al principio del texto, la imagen se recorta a las letras que ya se ven.
  const clip = (await page.locator(".row.video .clip.text").boundingBox())!;
  const ruler = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(clip.x + 4, ruler.y + ruler.height / 2);
  await expect(page.locator(".program clipPath[id^='rv-'] path")).toHaveCount(1);
  // En el inspector se puede cambiar a palabra a palabra.
  await page.locator(".row.video .clip.text").click();
  await page.locator(".inspector").getByRole("combobox", { name: "Aparición del texto" }).selectOption("words");
  await expect.poll(async () => {
    const c = (await videoTracks())[1]!.clips[0]!;
    return c.source.type === "text" ? c.source.text.reveal?.kind : null;
  }).toBe("words");
  // Pasada la aparición, se ve entero.
  await page.mouse.click(clip.x + clip.width - 4, ruler.y + ruler.height / 2);
  await expect(page.locator(".program clipPath[id^='rv-']")).toHaveCount(0);
});

test("un fondo degradado detrás del vídeo, editado en el inspector", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  // El cabezal, al principio del vídeo.
  await seekInto(page, page.locator(".row.video .clip").first());
  await page.getByRole("tab", { name: "Títulos" }).click();
  // Las miniaturas de los fondos son el propio degradado.
  const preset = page.locator(".titles .card", { hasText: "Atardecer" });
  await expect(preset.locator(".stage")).toHaveCSS("background-image", /linear-gradient/);
  await preset.hover();
  await preset.locator(".add").click();
  // La pista de vídeo está ocupada en el cabezal: el fondo va a una pista nueva DEBAJO.
  await expect.poll(async () => (await videoTracks()).length).toBe(2);
  const tracks = await videoTracks();
  const bg = tracks[0]!.clips[0]!;
  expect(bg.source.type).toBe("fill");
  await expect(page.locator(".row.video .clip.bg")).toHaveCount(1);
  const inspector = page.locator(".inspector");
  await expect(inspector.getByRole("tab", { name: "Fondo" })).toHaveAttribute("aria-selected", "true");
  // Cambiar a radial y a color liso desde el inspector.
  await inspector.getByRole("radio", { name: "Radial" }).click();
  await expect.poll(async () => {
    const c = (await videoTracks())[0]!.clips[0]!;
    return c.source.type === "fill" ? c.source.fill.kind : null;
  }).toBe("radial");
  await inspector.getByRole("button", { name: "Intercambiar colores" }).click();
  await expect.poll(async () => {
    const c = (await videoTracks())[0]!.clips[0]!;
    return c.source.type === "fill" ? c.source.fill.color : null;
  }).toBe("#8b3fb8");
  // En el monitor se dibuja con el degradado de CSS.
  await seekInto(page, page.locator(".row.video .clip.bg"));
  await expect(page.locator(".program .clipbox.shown .bgfill")).toHaveCSS("background-image", /radial-gradient/);
  // Deshacer vuelve al color anterior.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => {
    const c = (await videoTracks())[0]!.clips[0]!;
    return c.source.type === "fill" ? c.source.fill.color : null;
  }).toBe("#ff7a59");
  await expect(inspector.getByLabel("Primer color")).toHaveValue("#ff7a59");
  await page.screenshot({ path: resolve(SHOTS, "creative-background.png") });
});

test("imagen en imagen y copiar los efectos de un clip a otro", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Plano VP9.webm");
  const clips = page.locator(".row.video .clip");
  await expect(clips).toHaveCount(2);
  await clips.first().click();
  await page.getByRole("tab", { name: "Efectos" }).click();
  await page.getByRole("button", { name: "Composición: Esquina superior derecha" }).click();
  await page.getByRole("button", { name: "Filtros: Cálido" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.clips[0]!.look?.transform?.scale).toBe(0.35);
  const first = (await videoTracks())[0]!.clips[0]!;
  expect(first.look!.transform!.x).toBeGreaterThan(0.2);
  expect(first.look!.transform!.y).toBeLessThan(-0.2);
  await seekInto(page, clips.first());
  await page.locator(".effects").getByRole("heading", { name: "Composición" }).scrollIntoViewIfNeeded();
  await page.screenshot({ path: resolve(SHOTS, "creative-pip.png") });
  // Copiar los efectos (menú del clip) y pegarlos en el segundo con Ctrl+Alt+V.
  await clips.first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Copiar efectos" }).click();
  await clips.nth(1).click();
  await page.keyboard.press("Control+Alt+v");
  await expect.poll(async () => JSON.stringify((await videoTracks())[0]!.clips[1]!.look)).toBe(JSON.stringify(first.look));
  // Un solo paso de deshacer.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await videoTracks())[0]!.clips[1]!.look?.transform).toBeUndefined();
});

test("transiciones dinámicas: fallo digital y fuga de luz en el monitor", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await addWithPlus(page, "Vertical VP9.webm");
  await page.getByRole("tab", { name: "Transiciones" }).click();
  // Los grupos dinámicos van primero en el catálogo.
  await expect(page.locator(".transitions h3").first()).toHaveText("Dinámicas");
  const glitch = page.locator(".transitions .card", { hasText: "Fallo digital" });
  await glitch.scrollIntoViewIfNeeded();
  const from = (await glitch.boundingBox())!;
  const second = (await page.locator(".row.video .clip").nth(1).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + 40);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 40, { steps: 3 });
  await page.mouse.move(second.x + 2, second.y + second.height / 2, { steps: 12 });
  await page.mouse.up();
  await expect.poll(async () => (await videoTracks())[0]!.transitions?.[0]?.kind).toBe("glitch");
  // Justo antes del corte: separación de colores (desplazamientos en el filtro SVG).
  const ruler = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(second.x - 3, ruler.y + ruler.height / 2);
  await expect(page.locator(".program filter feOffset").first()).toBeAttached();
  await page.screenshot({ path: resolve(SHOTS, "transition-glitch.png") });
  // Fuga de luz: luces cálidas fusionadas en modo trama encima.
  await page.locator(".timeline .transition").click();
  await page.locator(".transition-inspector .kind", { hasText: "Fuga de luz" }).click();
  await expect.poll(async () => (await videoTracks())[0]!.transitions![0]!.kind).toBe("lightLeak");
  await expect(page.locator(".program .glow")).toHaveCount(2);
  await expect(page.locator(".program .glow").first()).toHaveCSS("mix-blend-mode", "screen");
  await page.screenshot({ path: resolve(SHOTS, "transition-light-leak.png") });
  // Voltear: el clip se aplasta en horizontal.
  await page.locator(".transition-inspector .kind", { hasText: "Voltear en vertical" }).click();
  await page.locator(".transition-inspector .kind", { hasText: /^Voltear$/ }).click();
  await expect.poll(async () => (await videoTracks())[0]!.transitions![0]!.kind).toBe("flipH");
});

test("aplicar una transición a todos los cortes", async ({ page }) => {
  for (const n of ["Plano VP9.webm", "Vertical VP9.webm", "Plano VP9.webm"]) await addWithPlus(page, n);
  await expect(page.locator(".row.video .clip")).toHaveCount(3);
  const [a, b] = (await videoTracks())[0]!.clips;
  await fetch(`${CORE}/invoke/timeline_edit`, {
    method: "POST",
    body: JSON.stringify({ op: { op: "addTransition", leftClipId: a!.id, rightClipId: b!.id, kind: "swipeLeft", frames: 12 } }),
  });
  await expect(page.locator(".timeline .transition")).toHaveCount(1);
  await page.locator(".timeline .transition").click();
  await page.locator(".transition-inspector").getByRole("button", { name: /Aplicar a todos los cortes \(2\)/ }).click();
  await expect.poll(async () => (await videoTracks())[0]!.transitions?.map((t) => `${t.kind}:${t.frames}`)).toEqual(["swipeLeft:12", "swipeLeft:12"]);
  // Un solo paso de deshacer.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await videoTracks())[0]!.transitions?.length).toBe(1);
});

test("animaciones de entrada y salida desde el panel de efectos", async ({ page }) => {
  await addWithPlus(page, "Plano VP9.webm");
  await page.locator(".row.video .clip").first().click();
  await page.getByRole("tab", { name: "Efectos" }).click();
  await page.getByRole("button", { name: "Animaciones de entrada: Rebote" }).click();
  await page.getByRole("button", { name: "Animaciones de salida: Remolino" }).click();
  await expect.poll(async () => {
    const l = (await videoTracks())[0]!.clips[0]!.look;
    return `${l?.animIn?.kind}/${l?.animOut?.kind}`;
  }).toBe("bounce/spiral");
  // Al principio del clip, el monitor lo muestra más pequeño (está rebotando).
  const clip = (await page.locator(".row.video .clip").first().boundingBox())!;
  const ruler = (await page.locator(".timeline .ruler").boundingBox())!;
  await page.mouse.click(clip.x + 2, ruler.y + ruler.height / 2);
  await expect.poll(async () => (await page.locator(".program .clipbox.shown .layer").getAttribute("style")) ?? "").toMatch(/scale\(0\.[0-9]/);
  await page.locator(".effects").getByRole("heading", { name: "Animaciones de entrada" }).scrollIntoViewIfNeeded();
  await page.screenshot({ path: resolve(SHOTS, "animations.png") });
});
