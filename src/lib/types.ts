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

export type Fit = "contain" | "cover" | "stretch";

export interface Transform {
  x: number;
  y: number;
  scale: number;
  rotation: number;
  flipH: boolean;
  flipV: boolean;
}

/** Ruedas de color por canal (R, G, B): elevación, gamma y ganancia. */
export interface ColorWheels {
  lift: [number, number, number];
  gamma: [number, number, number];
  gain: [number, number, number];
}

export interface ColorAdjust {
  brightness: number;
  contrast: number;
  saturation: number;
  temperature: number;
  tint: number;
  hue: number;
  sepia: number;
  blur: number;
  vignette: number;
  /** Ruedas de color (se omite si son neutras; un parche puede traer solo alguna). */
  wheels?: Partial<ColorWheels>;
}

export type AnimKind =
  | "none"
  | "fade"
  | "slideLeft"
  | "slideRight"
  | "slideUp"
  | "slideDown"
  | "zoom"
  | "kenBurns"
  | "rotate"
  | "bounce"
  | "blurIn"
  | "swing"
  | "drop"
  | "swipeIn"
  | "stretchIn"
  | "flip"
  | "spiral"
  | "shake"
  | "glitch";

export interface Animation {
  kind: AnimKind;
  frames: Frame;
}

export type MaskShape = "none" | "rectangle" | "ellipse";

export interface Mask {
  shape: MaskShape;
  cx: number;
  cy: number;
  width: number;
  height: number;
  feather: number;
  invert: boolean;
}

/** Aspecto de un clip tal y como llega del núcleo (los valores neutros se omiten). */
/** Cómo se llega de un fotograma clave al siguiente. */
export type Ease = "linear" | "smooth" | "hold";

/** Valor de una propiedad en un fotograma del clip (relativo a su inicio). */
export interface Key {
  frame: Frame;
  value: number;
  /** Por omisión, `smooth`. */
  ease?: Ease;
}

export type KeyProp = "x" | "y" | "scale" | "rotation" | "opacity" | "volume";
export type Keyframes = Record<KeyProp, Key[]>;

export type EqPreset = "none" | "voice" | "bassBoost" | "bassCut" | "treble" | "radio";

export type BlendMode = "normal" | "multiply" | "screen" | "overlay" | "darken" | "lighten" | "add" | "difference" | "softLight";

/** Clave de color (croma). */
export interface ChromaKey {
  color: string;
  similarity: number;
  softness: number;
  spill: number;
}

/** Recorte de los bordes, en fracciones del clip. */
export interface Crop {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** LUT 3D del proyecto aplicada a un clip. */
export interface LutRef {
  id: Uuid;
  /** Mezcla con el original (0–1). */
  intensity: number;
}

/** LUT 3D importada en el proyecto. */
export interface LutItem {
  id: Uuid;
  name: string;
  path: string;
  relativePath?: string | null;
}

/** Tabla de una LUT tal y como la usa la exportación (RGB de 8 bits, el rojo varía más deprisa). */
export interface LutTable {
  size: number;
  domainMin: [number, number, number];
  domainMax: [number, number, number];
  rgb: number[];
}

/** Efectos de vídeo que duran todo el clip (style.rs, `EffectKind`). */
export type EffectKind = "shake" | "glitch" | "rgbPulse" | "zoomPulse" | "heartbeat" | "blurPulse" | "flicker" | "float" | "swing";

/** Efecto aplicado a un clip: intensidad (0–1) y rapidez (1 = normal). */
export interface ClipEffect {
  kind: EffectKind;
  intensity: number;
  speed: number;
}

export interface LookData {
  lut?: LutRef | null;
  crop?: Partial<Crop>;
  blend?: BlendMode;
  chroma?: Partial<ChromaKey> | null;
  keyframes?: Partial<Keyframes>;
  fit?: Fit;
  transform?: Partial<Transform>;
  opacity?: number;
  fadeIn?: Frame;
  fadeOut?: Frame;
  color?: Partial<ColorAdjust>;
  animIn?: Partial<Animation>;
  animOut?: Partial<Animation>;
  mask?: Partial<Mask>;
  effect?: ClipEffect | null;
}

/** Aspecto con todos los valores (ver `lookOf`). */
export interface Look {
  lut: LutRef | null;
  crop: Crop;
  blend: BlendMode;
  chroma: ChromaKey | null;
  keyframes: Keyframes;
  fit: Fit;
  transform: Transform;
  opacity: number;
  fadeIn: Frame;
  fadeOut: Frame;
  color: ColorAdjust;
  animIn: Animation;
  animOut: Animation;
  mask: Mask;
  effect: ClipEffect | null;
}

export type TextAlign = "left" | "center" | "right";

export interface TextSpec {
  content: string;
  font: string;
  bold: boolean;
  italic: boolean;
  size: number;
  color: string;
  align: TextAlign;
  lineHeight: number;
  letterSpacing: number;
  outline: number;
  outlineColor: string;
  shadow: boolean;
  shadowColor: string;
  background: boolean;
  backgroundColor: string;
  backgroundOpacity: number;
  /** Aparición progresiva (se omite si no hay). */
  reveal?: Reveal;
}

export type RevealKind = "none" | "typewriter" | "words" | "lines";

export interface Reveal {
  kind: RevealKind;
  frames: Frame;
}

/** Zona de un carácter en la imagen de un texto (fracciones). */
export interface RevealUnit {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  word: number;
  line: number;
}

export type TransitionKind =
  | "dissolve"
  | "dipToBlack"
  | "dipToWhite"
  | "wipeRight"
  | "wipeLeft"
  | "wipeUp"
  | "wipeDown"
  | "pushLeft"
  | "pushRight"
  | "slideLeft"
  | "slideRight"
  | "zoomIn"
  | "iris"
  | "blurDissolve"
  | "crossZoom"
  | "spin"
  | "whipLeft"
  | "whipRight"
  | "pushUp"
  | "pushDown"
  | "slideUp"
  | "slideDown"
  | "zoomOut"
  | "blindsH"
  | "blindsV"
  | "clockWipe"
  | "diamond"
  | "doorsOpenH"
  | "doorsOpenV"
  | "boxIn"
  | "wipeDiagonal"
  | "flash"
  | "swipeLeft"
  | "swipeRight"
  | "swipeUp"
  | "swipeDown"
  | "glitch"
  | "rgbSplit"
  | "shake"
  | "lightLeak"
  | "filmBurn"
  | "bounceUp"
  | "bounceLeft"
  | "stretch"
  | "flipH"
  | "flipV"
  | "zoomSpin"
  | "bars"
  | "punchZoom"
  | "star"
  | "heart"
  | "hexagon"
  | "cross"
  | "softWipeRight"
  | "softWipeLeft"
  | "softWipeUp"
  | "softWipeDown"
  | "softWipeDiagonal"
  | "softIris";

export interface Transition {
  id: Uuid;
  left: Uuid;
  right: Uuid;
  kind: TransitionKind;
  frames: Frame;
}

export type FillKind = "solid" | "linear" | "radial";

/** Fondo de color o degradado. */
export interface Fill {
  kind: FillKind;
  color: string;
  color2: string;
  /** Grados, como en CSS (0 = hacia arriba, 90 = hacia la derecha). */
  angle: number;
}

export type ClipSource = { type: "media"; mediaId: Uuid } | { type: "text"; text: TextSpec } | { type: "fill"; fill: Fill };

export interface TextPreview {
  path: string;
  width: number;
  height: number;
  frameHeight: number;
  units: RevealUnit[];
}

/** Efectos de voz (style.rs, `VoiceFx`). */
export type VoiceFx = "none" | "echo" | "room" | "hall";

/** Curvas de velocidad predefinidas (timeline/speed.rs). */
export type SpeedPreset = "montage" | "hero" | "bullet" | "jumpCut" | "flashIn" | "flashOut" | "slowDown" | "speedUp";

/** Curva aplicada a un clip: cuál y qué trozo de ella usa. */
export interface SpeedCurve {
  preset: SpeedPreset;
  from?: number;
  to?: number;
}

export interface Clip {
  id: Uuid;
  source: ClipSource;
  start: Frame;
  duration: Frame;
  sourceInUs: number;
  speed: number;
  linkId?: Uuid;
  enabled: boolean;
  muted: boolean;
  audioDetached: boolean;
  volume: number;
  audioFadeIn?: Frame;
  audioFadeOut?: Frame;
  look?: LookData;
  freeze?: boolean;
  /** Ecualización del sonido (se omite si no hay). */
  eq?: EqPreset;
  /** Efecto de voz (se omite si no hay). */
  voice?: VoiceFx;
  /** Curva de velocidad; `speed` es entonces la velocidad media. */
  speedCurve?: SpeedCurve;
}

export interface Track {
  id: Uuid;
  kind: TrackKind;
  name: string;
  locked: boolean;
  hidden: boolean;
  muted: boolean;
  /** Ganancia lineal de la pista (1 si se omite). */
  volume?: number;
  solo?: boolean;
  height: TrackHeight;
  clips: Clip[];
  transitions?: Transition[];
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
  | {
      op: "setClipProps";
      clipIds: Uuid[];
      enabled?: boolean;
      muted?: boolean;
      volume?: number;
      audioDetached?: boolean;
      audioFadeIn?: Frame;
      audioFadeOut?: Frame;
      eq?: EqPreset;
      voice?: VoiceFx;
    }
  | { op: "updateLook"; clipIds: Uuid[]; patch: unknown; label?: string }
  | { op: "setSpeed"; clipIds: Uuid[]; speed: number }
  | { op: "setSpeedCurve"; clipIds: Uuid[]; preset: SpeedPreset | null }
  | { op: "addText"; text: TextSpec; trackId?: Uuid | null; start: Frame; duration?: Frame | null; look?: LookData | null }
  | { op: "updateText"; clipId: Uuid; patch: Partial<TextSpec> }
  | { op: "addTransition"; leftClipId: Uuid; rightClipId: Uuid; kind: TransitionKind; frames: Frame }
  | { op: "updateTransition"; transitionId: Uuid; kind?: TransitionKind; frames?: Frame }
  | { op: "removeTransition"; transitionId: Uuid }
  | { op: "freezeFrame"; clipId: Uuid; frame: Frame; duration: Frame }
  | { op: "splitAt"; clipId: Uuid; frames: Frame[]; label?: string }
  | { op: "separateAudio"; clipIds: Uuid[] }
  | { op: "link"; clipIds: Uuid[] }
  | { op: "unlink"; clipIds: Uuid[] }
  | { op: "addTrack"; kind: TrackKind; index?: number | null }
  | { op: "removeTrack"; trackId: Uuid }
  | { op: "batch"; ops: TimelineOp[]; label: string }
  | { op: "addFill"; fill: Fill; trackId?: Uuid | null; start: Frame; duration?: Frame }
  | { op: "updateFill"; clipId: Uuid; patch: Partial<Fill> }
  | { op: "updateTrack"; trackId: Uuid; name?: string; locked?: boolean; hidden?: boolean; muted?: boolean; height?: TrackHeight; volume?: number; solo?: boolean }
  | { op: "moveTrack"; trackId: Uuid; index: number }
  | { op: "addMarker"; frame: Frame; name?: string; color?: string }
  | { op: "addMarkers"; frames: Frame[]; name?: string; color?: string; label?: string }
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
  luts?: LutItem[];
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
  checkUpdates: boolean;
  autoUpdate: boolean;
  /** Transiciones, animaciones y efectos favoritos (p. ej. `transition:dissolve`). */
  favorites?: string[];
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

export type DenoiseStrength = "light" | "medium" | "strong";
/** Procesado de un clip en un archivo nuevo (el original no se toca). */
export type ClipProcess = { kind: "reverse" } | { kind: "denoise"; strength: DenoiseStrength };

export type JobKind = "import" | "thumbnail" | "waveform" | "filmstrip" | "proxy" | "collect" | "relink" | "export" | "analyze";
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
  /** Ya hay un archivo ahí: se pregunta antes de reemplazarlo. */
  exists: boolean;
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
