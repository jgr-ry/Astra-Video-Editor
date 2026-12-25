// Sustituye el puente IPC de Tauri: los comandos van al núcleo REAL a través
// del servidor del arnés (crates/astra-core/examples/harness_server.rs), que
// abre una copia limpia del proyecto de pruebas en cada carga de página.
// Solo se usa en las pruebas de extremo a extremo.

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { ProjectSnapshot } from "../src/lib/types";

const CORE = "http://127.0.0.1:1431";

async function core(path: string, args?: unknown): Promise<unknown> {
  // text/plain evita la petición previa de CORS.
  const r = await fetch(`${CORE}${path}`, { method: "POST", body: JSON.stringify(args ?? {}), headers: { "Content-Type": "text/plain" } });
  const body = await r.json();
  if (!r.ok) throw body;
  return body;
}

async function pollEvents() {
  try {
    const events = (await (await fetch(`${CORE}/events`)).json()) as Array<{ event: string; payload: unknown }>;
    for (const e of events) await emit(e.event, e.payload);
  } catch {
    // El servidor puede estar ocupado; se reintenta en la siguiente vuelta.
  }
  setTimeout(pollEvents, 120);
}

declare global {
  interface Window {
    __TAURI_INTERNALS__: { convertFileSrc: (path: string, protocol?: string) => string };
    __harnessCalls: string[];
    __harnessDialog?: string | string[] | null;
  }
}

const fsUrl = (path: string) => `/@fs${path.startsWith("/") ? "" : "/"}${path}`;

async function boot() {
  let snapshot = (await core("/reset")) as ProjectSnapshot;
  window.__harnessCalls = [];

  mockWindows("main");
  mockIPC(
    async (cmd, payload) => {
      window.__harnessCalls.push(cmd);
      const args = (payload ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "app_info":
          return {
            appVersion: "0.1.0",
            ffmpegVersion: "ffmpeg (pruebas)",
            ffmpegError: null,
            encoders: { available: [], workingHardware: [], proxy: { name: "libx264", hardware: false, container: "mp4" } },
            cacheDir: "/tmp",
            dataDir: "/tmp",
          };
        case "get_settings":
          return { theme: "dark", accentColor: "#5b8cff", autosaveEnabled: true, autosaveIntervalSecs: 120, autoProxy: true, reduceMotion: true, checkUpdates: true, autoUpdate: true };
        case "update_settings":
          return args.settings;
        case "update_info":
          return { current: "0.1.0", supported: true, updatedTo: null };
        case "update_check":
          return { version: "0.9.0", notes: "Primera novedad\nSegunda novedad", date: null };
        case "update_install":
          throw "unsaved";
        case "update_hold":
          return null;
        case "take_startup_file":
          return null;
        case "media_waveform": {
          snapshot = ((await core("/invoke/project_snapshot")) as ProjectSnapshot | null) ?? snapshot;
          const rt = snapshot.mediaRuntime[args.id as string];
          if (!rt?.waveform) throw { code: "not_found", message: "sin forma de onda" };
          return (await fetch(fsUrl(rt.waveform))).arrayBuffer();
        }
        case "plugin:window|is_maximized":
        case "plugin:window|is_fullscreen":
          return false;
        case "plugin:log|log":
          return null;
        case "plugin:dialog|open":
          // Las pruebas fijan de antemano qué «elige» el usuario.
          return window.__harnessDialog ?? null;
        default:
          if (cmd.startsWith("plugin:")) throw { code: "harness", message: `Comando no simulado en las pruebas: ${cmd}` };
          return core(`/invoke/${cmd}`, args);
      }
    },
    { shouldMockEvents: true },
  );
  window.__TAURI_INTERNALS__.convertFileSrc = (path: string) => fsUrl(path);
  void pollEvents();
  await import("../src/main");
}

void boot();
