// Sustituye el puente IPC de Tauri por la instantánea que generó astra-core
// (ver global-setup.ts). Solo se usa en las pruebas de extremo a extremo.

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { ProjectSnapshot } from "../src/lib/types";

declare global {
  interface Window {
    __TAURI_INTERNALS__: { convertFileSrc: (path: string, protocol?: string) => string };
    __harnessCalls: string[];
  }
}

const fsUrl = (path: string) => `/@fs${path.startsWith("/") ? "" : "/"}${path}`;

async function boot() {
  const snapshot: ProjectSnapshot = await (await fetch("/e2e/.fixture/snapshot.json")).json();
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
          return { theme: "dark", accentColor: "#5b8cff", autosaveEnabled: true, autosaveIntervalSecs: 120, autoProxy: true, reduceMotion: true };
        case "update_settings":
          return args.settings;
        case "list_templates":
        case "recent_projects":
        case "list_recoveries":
        case "list_jobs":
          return [];
        case "take_startup_file":
          return null;
        case "project_snapshot":
          return snapshot;
        case "media_waveform": {
          const rt = snapshot.mediaRuntime[args.id as string];
          if (!rt?.waveform) throw { code: "not_found", message: "sin forma de onda" };
          return (await fetch(fsUrl(rt.waveform))).arrayBuffer();
        }
        case "plugin:window|is_maximized":
        case "plugin:window|is_fullscreen":
          return false;
        case "plugin:log|log":
          return null;
        default:
          throw { code: "harness", message: `Comando no simulado en las pruebas: ${cmd}` };
      }
    },
    { shouldMockEvents: true },
  );
  window.__TAURI_INTERNALS__.convertFileSrc = (path: string) => fsUrl(path);
  await import("../src/main");
}

void boot();
