import { beforeEach, describe, expect, it } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useJobs } from "./jobs";

describe("whenFinished", () => {
  beforeEach(() => setActivePinia(createPinia()));

  it("resuelve aunque el aviso de «terminado» llegue antes de empezar a esperar", async () => {
    const jobs = useJobs();
    jobs.apply({ type: "finished", id: "j1", outcome: { status: "failed", error: { kind: "ffmpeg", message: "fallo" } } } as never);
    const done = await jobs.whenFinished("j1");
    expect(done.state).toBe("failed");
  });
});
