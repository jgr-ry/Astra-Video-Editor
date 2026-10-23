// Formatos legibles para la interfaz (en español).

import type { MediaItem, PreviewSupport, VideoInfo } from "./types";

const nf1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1 });
const nf0 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 0 });

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = bytes / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? nf0.format(v) : nf1.format(v)} ${units[i]}`;
}

export function formatBitrate(bps: number | null | undefined): string {
  if (bps == null || !Number.isFinite(bps)) return "—";
  if (bps >= 1_000_000) return `${nf1.format(bps / 1_000_000)} Mb/s`;
  return `${nf0.format(bps / 1000)} kb/s`;
}

export function formatSampleRate(hz: number | null | undefined): string {
  if (!hz) return "—";
  return `${nf1.format(hz / 1000)} kHz`;
}

export function formatChannels(n: number | null | undefined, layout?: string | null): string {
  if (!n) return "—";
  if (layout === "mono" || n === 1) return "Mono";
  if (layout === "stereo" || n === 2) return "Estéreo";
  if (layout === "5.1" || layout === "5.1(side)") return "5.1";
  if (layout === "7.1") return "7.1";
  return `${n} canales`;
}

const CODEC_NAMES: Record<string, string> = {
  h264: "H.264",
  hevc: "H.265 (HEVC)",
  av1: "AV1",
  vp8: "VP8",
  vp9: "VP9",
  prores: "Apple ProRes",
  dnxhd: "Avid DNxHD/HR",
  mpeg4: "MPEG-4 Parte 2",
  mpeg2video: "MPEG-2",
  mjpeg: "Motion JPEG",
  png: "PNG",
  aac: "AAC",
  mp3: "MP3",
  opus: "Opus",
  vorbis: "Vorbis",
  flac: "FLAC",
  ac3: "Dolby Digital (AC-3)",
  eac3: "Dolby Digital Plus",
  alac: "Apple Lossless",
};

export function codecName(codec: string | null | undefined): string {
  if (!codec) return "—";
  if (codec.startsWith("pcm_")) return `PCM (${codec.slice(4)})`;
  return CODEC_NAMES[codec] ?? codec.toUpperCase();
}

export function containerName(container: string, path: string): string {
  const ext = path.split(".").pop()?.toUpperCase();
  if (container.includes("mp4") || container.includes("mov")) return ext === "MOV" ? "QuickTime (MOV)" : `MPEG-4 (${ext ?? "MP4"})`;
  if (container.includes("matroska")) return ext === "WEBM" ? "WebM" : "Matroska (MKV)";
  return ext ?? container;
}

export function displaySize(v: VideoInfo): [number, number] {
  return ((v.rotation % 180) + 180) % 180 === 90 ? [v.height, v.width] : [v.width, v.height];
}

export function resolutionLabel(w: number, h: number): string {
  const short = Math.min(w, h);
  const name = short >= 2160 ? "4K" : short >= 1440 ? "1440p" : short >= 1080 ? "1080p" : short >= 720 ? "720p" : null;
  return name ? `${w} × ${h} (${name})` : `${w} × ${h}`;
}

export function aspectLabel(w: number, h: number): string {
  if (!w || !h) return "—";
  const g = gcd(w, h);
  const a = w / g;
  const b = h / g;
  if (a <= 32 && b <= 32) return `${a}:${b}`;
  return nf1.format(w / h).replace(",", ",") + ":1";
}

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

export function previewSupportLabel(p: PreviewSupport): string {
  switch (p) {
    case "native":
      return "Se reproduce directamente";
    case "probable":
      return "Depende del equipo; si falla se usa un proxy";
    case "needsProxy":
      return "Necesita un proxy para verse";
  }
}

export function kindLabel(m: MediaItem): string {
  return m.kind === "video" ? "Vídeo" : m.kind === "audio" ? "Audio" : "Imagen";
}

const rtf = new Intl.RelativeTimeFormat("es-ES", { numeric: "auto" });

export function formatRelative(iso: string, now = Date.now()): string {
  const diff = (new Date(iso).getTime() - now) / 1000;
  const abs = Math.abs(diff);
  if (abs < 60) return "hace un momento";
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), "day");
  return new Date(iso).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleString("es-ES", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
}

/** Nombre de archivo de una ruta de Windows o Unix. */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function dirName(path: string): string {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i > 0 ? path.slice(0, i) : path;
}
