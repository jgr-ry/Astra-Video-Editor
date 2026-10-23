// Tipos que reflejan exactamente los que serializa astra-core (camelCase).
// Si cambias un struct en Rust, actualiza aquí su equivalente.

export type Uuid = string;

export interface Rational {
  num: number;
  den: number;
}

export type MediaKind = "video" | "audio" | "image";
export type PreviewSupport = "native" | "probable" | "needsProxy";

export interface Fingerprint {
  size: number;
  hash: string;
}

export interface VideoInfo {
  codec: string;
  codecLong: string;
  profile: string | null;
  width: number;
  height: number;
  pixelFormat: string | null;
  bitDepth: number | null;
  frameRate: Rational | null;
  nominalFrameRate: Rational | null;
  variableFrameRate: boolean;
  frameCount: number | null;
  rotation: number;
  colorSpace: string | null;
  colorTransfer: string | null;
  colorPrimaries: string | null;
  hdr: boolean;
  bitRate: number | null;
}

export interface AudioInfo {
  codec: string;
  codecLong: string;
  sampleRate: number | null;
  channels: number | null;
  channelLayout: string | null;
  bitRate: number | null;
}

export interface MediaInfo {
  container: string;
  containerLong: string;
  duration: number | null;
  bitRate: number | null;
  video: VideoInfo | null;
  audio: AudioInfo | null;
  videoStreamCount: number;
  audioStreamCount: number;
  creationTime: string | null;
}

export interface MediaItem {
  id: Uuid;
  name: string;
  path: string;
  relativePath?: string;
  kind: MediaKind;
  fingerprint: Fingerprint;
  info: MediaInfo;
  binId: Uuid | null;
  favorite: boolean;
  importedAt: string;
}

export interface MediaRuntime {
  online: boolean;
  changed: boolean;
  preview: PreviewSupport;
  thumbnail: string | null;
  waveform: string | null;
  proxy: string | null;
}

export interface Bin {
  id: Uuid;
  name: string;
  parentId: Uuid | null;
}

export interface Collection {
  id: Uuid;
  name: string;
  mediaIds: Uuid[];
}

export interface ProjectSettings {
  width: number;
  height: number;
  frameRate: Rational;
  sampleRate: number;
  audioChannels: number;
}

export interface Project {
  format: string;
  formatVersion: number;
  id: Uuid;
  name: string;
  createdAt: string;
  modifiedAt: string;
  appVersion: string;
  settings: ProjectSettings;
  media: MediaItem[];
  bins: Bin[];
  collections: Collection[];
}

export interface ProjectSnapshot {
  project: Project;
  path: string | null;
  dirty: boolean;
  revision: number;
  undoLabel: string | null;
  redoLabel: string | null;
  mediaRuntime: Record<Uuid, MediaRuntime>;
}

export interface RecoveryInfo {
  projectId: Uuid;
  projectName: string;
  originalPath: string | null;
  savedAt: string;
  mediaCount: number;
}

export interface OpenReport {
  snapshot: ProjectSnapshot;
  missing: Uuid[];
  relocated: Uuid[];
  recovery: RecoveryInfo | null;
}

export interface RecentProject {
  path: string;
  name: string;
  openedAt: string;
  exists: boolean;
}

export interface ProjectTemplate {
  id: string;
  name: string;
  description: string;
  aspect: string;
  settings: ProjectSettings;
}

export type Theme = "dark" | "light" | "system";

export interface AppSettings {
  theme: Theme;
  accentColor: string;
  autosaveEnabled: boolean;
  autosaveIntervalSecs: number;
  autoProxy: boolean;
  reduceMotion: boolean;
}

export interface ProxyEncoder {
  name: string;
  hardware: boolean;
  container: string;
}

export interface EncoderCatalog {
  available: string[];
  workingHardware: string[];
  proxy: ProxyEncoder | null;
}

export interface Capabilities {
  appVersion: string;
  ffmpegVersion: string | null;
  ffmpegError: string | null;
  encoders: EncoderCatalog | null;
  cacheDir: string;
  dataDir: string;
}

export interface CacheInfo {
  path: string;
  bytes: number;
}

export type JobKind = "import" | "thumbnail" | "waveform" | "proxy" | "collect" | "relink";
export type JobState = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export interface ErrorPayload {
  code: string;
  message: string;
}

export interface JobInfo {
  id: Uuid;
  kind: JobKind;
  label: string;
  state: JobState;
  progress: number | null;
  message: string | null;
  mediaId: Uuid | null;
  /** Solo en la interfaz: error del trabajo fallido. */
  error?: ErrorPayload;
}

export type JobOutcome =
  | { status: "succeeded" }
  | { status: "failed"; error: ErrorPayload }
  | { status: "cancelled" };

export type JobEvent =
  | ({ type: "queued" } & JobInfo)
  | { type: "started"; id: Uuid }
  | { type: "progress"; id: Uuid; progress: number | null; message: string | null }
  | { type: "finished"; id: Uuid; outcome: JobOutcome };

export type NoticeLevel = "info" | "warning" | "error";

export interface Notice {
  level: NoticeLevel;
  title: string;
  detail: string | null;
}
