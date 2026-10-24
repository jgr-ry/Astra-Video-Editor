// Mezcla de audio de la previsualización con Web Audio.
//
// Cada elemento multimedia del programa pasa por su propio nodo de ganancia
// hasta un bus maestro. Así el volumen de un clip puede superar el 100 %
// (hasta +12 dB, igual que en la exportación) y hay un analizador para los
// medidores de nivel. Si Web Audio no está disponible, se recurre al volumen
// del propio elemento (limitado al 100 %).

let ctx: AudioContext | null = null;
let master: GainNode | null = null;
let analysers: [AnalyserNode, AnalyserNode] | null = null;
const routed = new WeakMap<HTMLMediaElement, GainNode>();
const failed = new WeakSet<HTMLMediaElement>();

function context(): AudioContext | null {
  if (ctx) return ctx;
  const Ctor = typeof window !== "undefined" ? window.AudioContext : undefined;
  if (!Ctor) return null;
  try {
    ctx = new Ctor({ latencyHint: "interactive" });
    master = ctx.createGain();
    const splitter = ctx.createChannelSplitter(2);
    const left = ctx.createAnalyser();
    const right = ctx.createAnalyser();
    for (const a of [left, right]) {
      a.fftSize = 1024;
      a.smoothingTimeConstant = 0;
    }
    master.connect(ctx.destination);
    master.connect(splitter);
    splitter.connect(left, 0);
    splitter.connect(right, 1);
    analysers = [left, right];
  } catch {
    ctx = null;
  }
  return ctx;
}

/** Conecta el elemento al mezclador. Devuelve su nodo de ganancia o `null`. */
function route(el: HTMLMediaElement): GainNode | null {
  const existing = routed.get(el);
  if (existing) return existing;
  if (failed.has(el)) return null;
  const c = context();
  if (!c || !master) return null;
  try {
    const source = c.createMediaElementSource(el);
    const gain = c.createGain();
    source.connect(gain).connect(master);
    routed.set(el, gain);
    el.volume = 1;
    el.muted = false;
    return gain;
  } catch {
    failed.add(el);
    return null;
  }
}

/** Aplica la ganancia lineal (0–4) al elemento. */
export function setElementGain(el: HTMLMediaElement, gain: number) {
  const g = route(el);
  const value = Math.max(0, gain);
  if (g && ctx) {
    if (Math.abs(g.gain.value - value) > 0.0005) g.gain.setTargetAtTime(value, ctx.currentTime, 0.008);
    if (el.muted) el.muted = false;
    return;
  }
  const silent = value <= 0;
  if (el.muted !== silent) el.muted = silent;
  const v = Math.min(1, value);
  if (Math.abs(el.volume - v) > 0.005) el.volume = v;
}

/** El navegador exige un gesto del usuario para arrancar el audio. */
export function resumeAudio() {
  if (ctx && ctx.state === "suspended") void ctx.resume().catch(() => {});
}

const buf = new Float32Array(1024);

/** Nivel de pico actual de cada canal (0–1+), o `null` sin Web Audio. */
export function peakLevels(): [number, number] | null {
  if (!analysers || !ctx || ctx.state !== "running") return null;
  return analysers.map((a) => {
    a.getFloatTimeDomainData(buf);
    let peak = 0;
    for (let i = 0; i < buf.length; i++) {
      const v = Math.abs(buf[i]!);
      if (v > peak) peak = v;
    }
    return peak;
  }) as [number, number];
}

// --- Grupo de elementos reutilizables del monitor de programa ---

const pool: Record<"video" | "audio", HTMLMediaElement[]> = { video: [], audio: [] };
const POOL_MAX = 24;

/** Un elemento listo para usar (reciclado si hay alguno libre). */
export function acquireElement(kind: "video" | "audio"): HTMLMediaElement {
  const el = pool[kind].pop() ?? document.createElement(kind);
  // `crossorigin` antes de asignar `src`: Web Audio necesita acceso a las muestras.
  el.crossOrigin = "anonymous";
  el.preload = "auto";
  if (el instanceof HTMLVideoElement) {
    el.playsInline = true;
    el.disablePictureInPicture = true;
  }
  return el;
}

/** Devuelve un elemento al grupo: parado, en silencio y sin archivo (libera el decodificador). */
export function releaseElement(el: HTMLMediaElement) {
  el.pause();
  setElementGain(el, 0);
  el.removeAttribute("src");
  el.load();
  el.playbackRate = 1;
  el.style.filter = "";
  el.remove();
  const kind = el instanceof HTMLVideoElement ? "video" : "audio";
  if (pool[kind].length < POOL_MAX) pool[kind].push(el);
}
