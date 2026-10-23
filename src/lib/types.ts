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
  filmstrip: string | null;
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

// --- Línea de tiempo ---------------------------------------------------------

export type Frame = number;
export type TrackKind = "video" | "audio";
export type TrackHeight = "small" | "medium" | "large";

export interface Clip {
  id: Uuid;
  source: { type: "media"; mediaId: Uuid };
  start: Frame;
  duration: Frame;
  sourceInUs: number;
  speed: number;
  linkId?: Uuid;
  enabled: boolean;
  muted: boolean;
  audioDetached: boolean;
  volume: number;
}

export interface Track {
  id: Uuid;
  kind: TrackKind;
  name: string;
  locked: boolean;
  hidden: boolean;
  muted: boolean;
  height: TrackHeight;
  clips: Clip[];
}

export interface Marker {
  id: Uuid;
  frame: Frame;
  name: string;
  color: string;
}

export interface Timeline {
  tracks: Track[];
  markers: Marker[];
}

export type PlaceMode = "overwrite" | "insert";

export interface NewClip {
  mediaId: Uuid;
  trackId?: Uuid | null;
  start?: Frame | null;
  sourceInUs?: number | null;
  duration?: Frame | null;
}

export interface PasteClip {
  trackId: Uuid;
  trackKind: TrackKind;
  offset: Frame;
  clip: Clip;
}

export type TimelineOp =
  | { op: "addClips"; items: NewClip[]; mode?: PlaceMode }
  | { op: "moveClips"; clipIds: Uuid[]; delta: Frame; trackShift?: number; shiftKind?: TrackKind }
  | { op: "trimClip"; clipId: Uuid; edge: "start" | "end"; frame: Frame; ripple?: boolean }
  | { op: "split"; frame: Frame; clipIds?: Uuid[] | null }
  | { op: "deleteClips"; clipIds: Uuid[]; ripple?: boolean }
  | { op: "closeGap"; trackId: Uuid; frame: Frame }
  | { op: "slip"; clipId: Uuid; deltaUs: number }
  | { op: "roll"; leftClipId: Uuid; rightClipId: Uuid; frame: Frame }
  | { op: "duplicateClips"; clipIds: Uuid[] }
  | { op: "pasteClips"; clips: PasteClip[]; at: Frame }
  | { op: "setClipProps"; clipIds: Uuid[]; enabled?: boolean; muted?: boolean; volume?: number; audioDetached?: boolean }
  | { op: "separateAudio"; clipIds: Uuid[] }
  | { op: "link"; clipIds: Uuid[] }
  | { op: "unlink"; clipIds: Uuid[] }
  | { op: "addTrack"; kind: TrackKind; index?: number | null }
  | { op: "removeTrack"; trackId: Uuid }
  | { op: "updateTrack"; trackId: Uuid; name?: string; locked?: boolean; hidden?: boolean; muted?: boolean; height?: TrackHeight }
  | { op: "moveTrack"; trackId: Uuid; index: number }
  | { op: "addMarker"; frame: Frame; name?: string; color?: string }
  | { op: "updateMarker"; markerId: Uuid; frame?: Frame; name?: string; color?: string }
  | { op: "removeMarker"; markerId: Uuid };

export interface TimelineEditResult {
  outcome: { label: string; selection: Uuid[] };
  snapshot: ProjectSnapshot;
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
  timeline: Timeline;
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

export type JobKind = "import" | "thumbnail" | "waveform" | "filmstrip" | "proxy" | "collect" | "relink" | "export";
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

// --- Exportación ---

export type ExportFormat = "mp4H264" | "mp4Hevc" | "webmVp9" | "movProres" | "m4a" | "mp3" | "wav";
export type ExportQuality = "high" | "balanced" | "small";

export interface ExportSettings {
  path: string;
  format: ExportFormat;
  width: number;
  height: number;
  quality: ExportQuality;
  encoder?: string | null;
  hardware: boolean;
  range?: { start: Frame; end: Frame } | null;
}

export interface ExportEncoder {
  name: string;
  hardware: boolean;
  label: string;
}

export interface ExportOption {
  format: ExportFormat;
  label: string;
  description: string;
  extension: string;
  video: boolean;
  encoders: ExportEncoder[];
  available: boolean;
}

export interface ExportCheck {
  error: string | null;
  path: string;
  frames: number;
  durationSeconds: number;
  estimatedBytes: number;
  freeBytes: number | null;
  encoder: string | null;
  encoderLabel: string | null;
  hardware: boolean;
}

export interface ExportStarted {
  jobId: Uuid;
  path: string;
}
