import { defineConfig, devices } from "@playwright/test";

// Pruebas de la interfaz en Chromium (el motor de WebView2) con datos reales de astra-core.
export default defineConfig({
  testDir: "./e2e",
  globalSetup: "./e2e/global-setup.ts",
  timeout: 60_000,
  fullyParallel: false,
  reporter: [["list"]],
  outputDir: "./e2e/.artifacts/results",
  use: {
    ...devices["Desktop Chrome"],
    baseURL: "http://127.0.0.1:1430",
    viewport: { width: 1600, height: 1000 },
    deviceScaleFactor: 1,
  },
  // Un solo proceso: todas las pruebas comparten el núcleo del arnés.
  workers: 1,
  webServer: [
    {
      command: "pnpm vite --port 1430 --strictPort --host 127.0.0.1",
      url: "http://127.0.0.1:1430/e2e/harness.html",
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      // El núcleo real (astra-core) detrás de los comandos de la interfaz.
      command: "cargo run -q -p astra-core --example harness_server -- e2e/.fixture --port 1431",
      url: "http://127.0.0.1:1431/health",
      reuseExistingServer: false,
      timeout: 300_000,
    },
  ],
});
