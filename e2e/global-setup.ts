// Prepara los datos de las pruebas de extremo a extremo con el núcleo REAL:
// genera medios con FFmpeg, los importa con astra-core (análisis, miniaturas,
// formas de onda) y guarda la instantánea del proyecto que verá la interfaz.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));

export const FIXTURE_DIR = resolve(__dirname, ".fixture");

// Solo formatos que el Chromium de código abierto reproduce (sin H.264/AAC
// propietarios); WebView2 en Windows admite además H.264, AAC y, según el equipo, HEVC.
const MEDIA: Array<[string, string[]]> = [
  ["Plano VP9.webm", ["-f", "lavfi", "-i", "testsrc2=s=640x360:r=25:d=4", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=4", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "600k", "-g", "25", "-c:a", "libopus", "-shortest"]],
  ["Vertical VP9.webm", ["-f", "lavfi", "-i", "testsrc=s=360x640:r=30:d=2", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "400k"]],
  ["Tono.wav", ["-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*330*t):s=48000:d=3", "-c:a", "pcm_s16le"]],
  ["Imagen.png", ["-f", "lavfi", "-i", "testsrc=s=800x450:d=1", "-frames:v", "1"]],
];

function run(cmd: string, args: string[], cwd?: string) {
  const r = spawnSync(cmd, args, { cwd, stdio: "inherit" });
  if (r.status !== 0) throw new Error(`Falló: ${cmd} ${args.join(" ")}`);
}

export default function globalSetup() {
  const snapshot = join(FIXTURE_DIR, "snapshot.json");
  if (existsSync(snapshot) && !process.env.E2E_REGENERATE) return;
  rmSync(FIXTURE_DIR, { recursive: true, force: true });
  const media = join(FIXTURE_DIR, "media");
  mkdirSync(media, { recursive: true });
  for (const [name, args] of MEDIA) run("ffmpeg", ["-v", "error", "-y", ...args, join(media, name)]);
  run(
    "cargo",
    ["run", "-q", "-p", "astra-core", "--example", "demo_project", "--", join(FIXTURE_DIR, "Pruebas.astra"), media, "--cache", join(FIXTURE_DIR, "cache"), "--snapshot", snapshot],
    resolve(__dirname, ".."),
  );
}
