//! Ejecución de una exportación: mezcla de audio, decodificación de cada clip,
//! composición de capas y codificación final con FFmpeg.
//!
//! ```text
//!  clip A ─ ffmpeg (RGBA) ─┐
//!  clip B ─ ffmpeg (RGBA) ─┼─ Canvas (Rust) ─► ffmpeg (códec) ─► archivo temporal ─► archivo final
//!  imagen ─ 1 fotograma  ──┘                        ▲
//!  audio  ─ ffmpeg (f32) ─► mezcla en disco ────────┘
//! ```

use super::compose::Canvas;
use super::layer::{self, Placement};
use super::lut::Lut3d;
use super::plan::{RenderPlan, VideoSegment, VisualSource};
use super::text;
use crate::timeline::style::{animate, transition_frame, ChromaParams, Crop, Look};
use crate::timeline::Frame;
use super::presets::{audio_args, container_args, video_args, ExportFormat, Quality};
use crate::cancel::CancelToken;
use crate::ffmpeg::{run, run_streaming, stderr_tail, FfmpegTools};
use crate::rational::Rational;
use crate::{AstraError, Result};
use parking_lot::Mutex;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Todo lo necesario para exportar, ya validado.
#[derive(Debug, Clone)]
pub struct ExportSpec {
    pub plan: RenderPlan,
    pub output: PathBuf,
    pub format: ExportFormat,
    /// Codificador de vídeo (en formatos con vídeo).
    pub video_encoder: Option<String>,
    pub width: u32,
    pub height: u32,
    pub rate: Rational,
    pub sample_rate: u32,
    pub channels: u32,
    pub quality: Quality,
    /// Carpeta para archivos intermedios (se borra al terminar).
    pub work_dir: PathBuf,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub path: PathBuf,
    pub bytes: u64,
    pub frames: i64,
    pub seconds: f64,
}

/// Fotogramas de antelación con que se arranca la decodificación de un clip.
const PREFETCH_FRAMES: i64 = 6;

/// Borra la carpeta de trabajo y el archivo temporal pase lo que pase.
struct Cleanup {
    work_dir: PathBuf,
    temp_output: PathBuf,
    keep_output: bool,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work_dir);
        if !self.keep_output {
            let _ = std::fs::remove_file(&self.temp_output);
        }
    }
}

pub fn temp_output_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "export".into());
    let ext = output.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!(".{stem}.astra-parcial.{ext}"))
}

/// «Vídeo (2).mp4», el primer nombre libre junto a `output`.
fn free_sibling(output: &Path) -> Option<PathBuf> {
    let stem = output.file_stem()?.to_string_lossy().into_owned();
    let ext = output.extension()?.to_string_lossy().into_owned();
    (2..1000).map(|n| output.with_file_name(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists())
}

/// Exporta. `progress(fracción, mensaje)` informa del avance real.
pub fn run_export(tools: &FfmpegTools, spec: &ExportSpec, cancel: &CancelToken, progress: &dyn Fn(f64, Option<String>)) -> Result<ExportReport> {
    let started = Instant::now();
    std::fs::create_dir_all(&spec.work_dir)?;
    let temp_output = temp_output_path(&spec.output);
    let mut cleanup = Cleanup { work_dir: spec.work_dir.clone(), temp_output: temp_output.clone(), keep_output: false };

    let total = spec.plan.range.len();
    let video = spec.format.has_video();
    let audio_weight = if video { 0.08 } else { 0.9 };

    progress(0.0, Some("Mezclando el audio…".into()));
    let mix_path = spec.work_dir.join("mezcla.f32");
    mix_audio(tools, spec, &mix_path, cancel, &|f| progress(f * audio_weight, None))?;
    cancel.check()?;

    if video {
        render_video(tools, spec, &mix_path, &temp_output, cancel, &|done| {
            let f = audio_weight + (1.0 - audio_weight) * (done as f64 / total.max(1) as f64);
            let msg = (done % 15 == 0).then(|| format!("Fotograma {} de {}", done, total));
            progress(f.min(0.999), msg);
        })?;
    } else {
        progress(audio_weight, Some("Codificando el audio…".into()));
        let mut cmd = tools.ffmpeg_cmd();
        cmd.args(["-v", "error", "-y"]);
        cmd.args(raw_audio_input(spec, &mix_path));
        cmd.args(audio_args(spec.format, spec.quality, spec.sample_rate, spec.channels));
        cmd.args(container_args(spec.format));
        cmd.arg(&temp_output);
        let secs = total as f64 / spec.rate.as_f64();
        run(&mut cmd, cancel, Duration::from_secs_f64(secs * 2.0 + 120.0))?;
    }
    cancel.check()?;

    // Solo se reemplaza el archivo final cuando el temporal está completo.
    let bytes = std::fs::metadata(&temp_output).map(|m| m.len()).unwrap_or(0);
    if bytes == 0 {
        return Err(AstraError::Ffmpeg("el archivo exportado está vacío".into()));
    }
    if let Err(e) = std::fs::rename(&temp_output, &spec.output) {
        // El archivo anterior está en uso (p. ej. abierto en un reproductor): lo exportado, que
        // puede haber costado horas, se deja al lado con otro nombre.
        let Some(kept) = free_sibling(&spec.output).filter(|p| std::fs::rename(&temp_output, p).is_ok()) else { return Err(e.into()) };
        cleanup.keep_output = true;
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Err(AstraError::InvalidInput(format!(
            "No se pudo reemplazar «{}»: puede que esté abierto en otro programa. Lo exportado está al lado, en «{}».",
            name(&spec.output),
            name(&kept)
        )));
    }
    cleanup.keep_output = true;
    progress(1.0, Some("Exportación terminada".into()));
    Ok(ExportReport { path: spec.output.clone(), bytes, frames: total, seconds: started.elapsed().as_secs_f64() })
}

fn raw_audio_input(spec: &ExportSpec, mix: &Path) -> Vec<String> {
    vec![
        "-f".into(),
        "f32le".into(),
        "-ar".into(),
        spec.sample_rate.to_string(),
        "-ac".into(),
        spec.channels.to_string(),
        "-i".into(),
        mix.to_string_lossy().into_owned(),
    ]
}

// --- Audio --------------------------------------------------------------------

/// Muestras (por canal) que dura `frames` fotogramas.
fn frames_to_samples(frames: i64, rate: Rational, sample_rate: u32) -> u64 {
    let num = frames as i128 * sample_rate as i128 * rate.den as i128;
    let den = rate.num as i128;
    ((num + den / 2) / den).max(0) as u64
}

/// Cadena de `atempo` para cambiar la velocidad sin alterar el tono.
fn atempo_chain(speed: f64) -> Option<String> {
    if (speed - 1.0).abs() < 1e-6 || speed <= 0.0 {
        return None;
    }
    let mut parts = Vec::new();
    let mut s = speed;
    while s > 2.0 {
        parts.push("atempo=2.0".to_string());
        s /= 2.0;
    }
    while s < 0.5 {
        parts.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    parts.push(format!("atempo={s:.6}"));
    Some(parts.join(","))
}

/// Cambio de velocidad variable del sonido (como un disco que se acelera y frena:
/// cambia el tono, igual que la vista previa con `preservesPitch = false`). Recibe el
/// medio a trozos y entrega las muestras de salida que ya se pueden calcular.
struct Varispeed {
    timing: super::plan::CurveTiming,
    start_us: i64,
    channels: usize,
    sample_rate: f64,
    frames_per_sample: f64,
    /// Muestras del medio guardadas (intercaladas) y el índice de la primera.
    src: Vec<f32>,
    base: usize,
    /// Muestras de salida ya entregadas.
    done: u64,
}

impl Varispeed {
    /// Posición (en muestras del medio decodificado, con decimales) de la muestra de salida `j`.
    fn source_pos(&self, j: u64) -> f64 {
        let us = self.timing.source_us(j as f64 * self.frames_per_sample);
        (us - self.start_us as f64) / 1e6 * self.sample_rate
    }

    /// Tramo del medio que representa la muestra de salida `j`: su centro y su anchura
    /// (más de una muestra cuando va más rápido que el original).
    fn window(&self, j: u64) -> (f64, f64) {
        let pos = self.source_pos(j).max(0.0);
        (pos, (self.source_pos(j + 1) - pos).max(0.0))
    }

    /// Añade muestras del medio y deja en `out` las de salida que ya se pueden calcular.
    /// Acelerado, cada muestra es la media de su tramo de la señal interpolada (si no,
    /// los agudos se doblarían en sonidos que no existen); a velocidad normal o menor,
    /// se interpola.
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let ch = self.channels;
        self.src.extend_from_slice(input);
        let have = self.base + self.src.len() / ch;
        out.clear();
        loop {
            let (pos, step) = self.window(self.done);
            if step > 1.0 {
                // Integral exacta de la recta entre cada par de muestras, con los bordes
                // del tramo pesados por lo que ocupan.
                let (a, b) = ((pos - step / 2.0).max(0.0), pos + step / 2.0);
                let (first, last) = ((a.floor() as usize).max(self.base), b.floor() as usize);
                if last + 1 >= have || b <= a {
                    break;
                }
                for c in 0..ch {
                    let at = |i: usize| self.src[(i - self.base) * ch + c] as f64;
                    let mut acc = 0.0;
                    for k in first..=last {
                        let (t0, t1) = ((a - k as f64).max(0.0), (b - k as f64).min(1.0));
                        if t1 > t0 {
                            let (s0, s1) = (at(k), at(k + 1));
                            acc += (t1 - t0) * s0 + (s1 - s0) * (t1 * t1 - t0 * t0) / 2.0;
                        }
                    }
                    out.push((acc / (b - a)) as f32);
                }
            } else {
                let i = pos.floor() as usize;
                if i + 1 >= have {
                    break;
                }
                let t = (pos - i as f64) as f32;
                let (a, b) = ((i.max(self.base) - self.base) * ch, (i + 1 - self.base) * ch);
                for c in 0..ch {
                    out.push(self.src[a + c] * (1.0 - t) + self.src[b + c] * t);
                }
            }
            self.done += 1;
        }
        // Lo que ya no se va a usar se descarta.
        let (pos, step) = self.window(self.done);
        let keep_from = ((pos - step.max(1.0) / 2.0).max(0.0).floor() as usize).max(self.base);
        let drop = (keep_from - self.base).min(self.src.len() / ch);
        self.src.drain(..drop * ch);
        self.base += drop;
    }
}

/// Ecualización hecha aquí (para los clips con curva de velocidad): biquads en serie,
/// con su estado por canal.
struct EqChain {
    coefs: Vec<[f64; 5]>,
    /// Estado (x1, x2, y1, y2) de cada filtro y canal.
    state: Vec<[f64; 4]>,
    channels: usize,
}

impl EqChain {
    fn new(eq: crate::timeline::style::EqPreset, sample_rate: f64, channels: usize) -> Option<Self> {
        let coefs: Vec<[f64; 5]> = eq.filters().iter().map(|f| f.coefficients(sample_rate)).collect();
        (!coefs.is_empty()).then(|| Self { state: vec![[0.0; 4]; coefs.len() * channels], coefs, channels })
    }

    fn process(&mut self, buf: &mut [f32]) {
        for frame in buf.chunks_exact_mut(self.channels) {
            for (c, v) in frame.iter_mut().enumerate() {
                let mut x = *v as f64;
                for (k, [b0, b1, b2, a1, a2]) in self.coefs.iter().enumerate() {
                    let s = &mut self.state[k * self.channels + c];
                    let y = b0 * x + b1 * s[0] + b2 * s[1] - a1 * s[2] - a2 * s[3];
                    *s = [x, s[0], y, s[2]];
                    x = y;
                }
                *v = x as f32;
            }
        }
    }
}

/// Mezcla en un archivo de muestras f32 intercaladas, sumando clip a clip.
struct MixFile {
    file: File,
    channels: usize,
    total: u64,
    scratch: Vec<u8>,
}

impl MixFile {
    fn create(path: &Path, total_samples: u64, channels: usize) -> Result<Self> {
        let file = File::options().read(true).write(true).create(true).truncate(true).open(path)?;
        file.set_len(total_samples * channels as u64 * 4)?;
        Ok(Self { file, channels, total: total_samples, scratch: Vec::new() })
    }

    /// Suma `data` (intercalado) a partir de la muestra `at`.
    fn add(&mut self, at: u64, data: &[f32], gain: f32) -> Result<()> {
        if at >= self.total {
            return Ok(());
        }
        let max = ((self.total - at) as usize) * self.channels;
        let data = &data[..data.len().min(max)];
        let offset = at * self.channels as u64 * 4;
        self.scratch.resize(data.len() * 4, 0);
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(&mut self.scratch)?;
        for (i, v) in data.iter().enumerate() {
            let b = &mut self.scratch[i * 4..i * 4 + 4];
            let cur = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            b.copy_from_slice(&(cur + v * gain).to_le_bytes());
        }
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(&self.scratch)?;
        Ok(())
    }
}

fn mix_audio(tools: &FfmpegTools, spec: &ExportSpec, path: &Path, cancel: &CancelToken, progress: &dyn Fn(f64)) -> Result<()> {
    let total = frames_to_samples(spec.plan.range.len(), spec.rate, spec.sample_rate);
    let ch = spec.channels.max(1) as usize;
    let mut mix = MixFile::create(path, total, ch)?;
    let segments = &spec.plan.audio;
    for (i, seg) in segments.iter().enumerate() {
        cancel.check()?;
        let at = frames_to_samples(seg.out_start, spec.rate, spec.sample_rate);
        let wanted = frames_to_samples(seg.frames, spec.rate, spec.sample_rate).min(total.saturating_sub(at));
        if wanted == 0 {
            continue;
        }
        let mut cmd = tools.ffmpeg_cmd();
        cmd.args(["-v", "error", "-nostdin"]);
        cmd.args(["-ss", &format!("{:.6}", seg.source_start_us as f64 / 1e6)]);
        cmd.arg("-i").arg(&seg.path);
        cmd.args(["-vn", "-sn", "-dn"]);
        let mut filters: Vec<String> = Vec::new();
        // Un audio mono suena igual de fuerte por los dos altavoces, como en la
        // vista previa (FFmpeg, por defecto, lo repartiría a −3 dB).
        if seg.source_channels == Some(1) && ch == 2 {
            filters.push("pan=stereo|c0=c0|c1=c0".into());
        }
        if seg.curve.is_none() {
            if let Some(chain) = atempo_chain(seg.speed) {
                filters.push(chain);
            }
        }
        // Ecualización: los mismos biquads que usa la vista previa con Web Audio. Con
        // curva de velocidad va después del cambio de velocidad (como en la vista previa,
        // donde Web Audio filtra lo que sale del <video>), así que se hace aquí abajo.
        if seg.curve.is_none() {
            if let Some(chain) = seg.eq.ffmpeg_chain() {
                filters.push(chain);
            }
        }
        if !filters.is_empty() {
            cmd.args(["-af", &filters.join(",")]);
        }
        cmd.args(["-ar", &spec.sample_rate.to_string(), "-ac", &ch.to_string()]);
        // Con curva se lee todo el medio que recorre el tramo, y la velocidad la pone `Varispeed`.
        let read_secs = match seg.curve {
            Some(t) => (t.source_us(seg.frames as f64) - seg.source_start_us as f64) / 1e6 + 0.05,
            None => wanted as f64 / spec.sample_rate as f64,
        };
        cmd.args(["-t", &format!("{:.6}", read_secs.max(0.001))]);
        cmd.args(["-f", "f32le", "pipe:1"]);
        let mut vari = seg.curve.map(|timing| Varispeed {
            timing,
            start_us: seg.source_start_us,
            channels: ch,
            sample_rate: spec.sample_rate as f64,
            frames_per_sample: spec.rate.as_f64() / spec.sample_rate as f64,
            src: Vec::new(),
            base: 0,
            done: 0,
        });
        let mut decoded: Vec<f32> = Vec::new();
        let mut eq = if seg.curve.is_some() { EqChain::new(seg.eq, spec.sample_rate as f64, ch) } else { None };
        // Eco o reverberación: después de la ecualización, como en la vista previa.
        let mut voice = super::voice::VoiceChain::new(seg.voice, spec.sample_rate as f64, ch);

        let mut pending: Vec<u8> = Vec::new();
        let mut written: u64 = 0;
        let mut floats: Vec<f32> = Vec::new();
        let gain = seg.gain as f32;
        let varying = seg.fade_in > 0 || seg.fade_out > 0 || !seg.volume_keys.is_empty() || seg.xfade_in.is_some() || seg.xfade_out.is_some();
        let frames_per_sample = spec.rate.as_f64() / spec.sample_rate as f64;
        let frame_bytes = ch * 4;
        // Suma al mezclador un trozo ya procesado (con la envolvente de volumen).
        let emit = |chunk: &mut [f32], written: &mut u64, mix: &mut MixFile| -> Result<()> {
            if *written >= wanted {
                return Ok(());
            }
            let samples = (chunk.len() / ch) as u64;
            let take = samples.min(wanted - *written) as usize * ch;
            if varying {
                // Envolvente (volumen animado y fundidos), muestra a muestra.
                for (j, frame) in chunk[..take].chunks_exact_mut(ch).enumerate() {
                    let pos = seg.clip_offset as f64 + (*written + j as u64) as f64 * frames_per_sample;
                    let g = seg.gain_at(pos) as f32;
                    for v in frame {
                        *v *= g;
                    }
                }
            }
            mix.add(at + *written, &chunk[..take], if varying { 1.0 } else { gain * seg.track_gain as f32 })?;
            *written += samples.min(wanted - *written);
            Ok(())
        };
        let secs = read_secs.max(wanted as f64 / spec.sample_rate as f64);
        run_streaming(&mut cmd, cancel, Duration::from_secs_f64(secs * 4.0 + 120.0), |bytes| {
            pending.extend_from_slice(bytes);
            let whole = pending.len() / frame_bytes * frame_bytes;
            if whole == 0 || written >= wanted {
                pending.drain(..whole);
                return Ok(());
            }
            if let Some(v) = vari.as_mut() {
                decoded.clear();
                decoded.extend(pending[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
                v.push(&decoded, &mut floats);
                pending.drain(..whole);
                if floats.is_empty() {
                    return Ok(());
                }
                if let Some(eq) = eq.as_mut() {
                    eq.process(&mut floats);
                }
            } else {
                floats.clear();
                floats.extend(pending[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
                pending.drain(..whole);
            }
            match voice.as_mut() {
                Some(v) => {
                    let mut out = v.process(&floats);
                    emit(&mut out, &mut written, &mut mix)
                }
                None => emit(&mut floats, &mut written, &mut mix),
            }
        })
        .map_err(|e| match e {
            AstraError::Ffmpeg(msg) => AstraError::Ffmpeg(format!("audio de {}: {msg}", file_name(&seg.path))),
            other => other,
        })?;
        // El efecto de voz devuelve al final lo que aún tenía pendiente.
        if let Some(v) = voice.as_mut() {
            let mut rest = v.finish();
            emit(&mut rest, &mut written, &mut mix)?;
        }
        progress((i + 1) as f64 / segments.len() as f64);
    }
    progress(1.0);
    Ok(())
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

// --- Vídeo --------------------------------------------------------------------

/// Proceso de FFmpeg que entrega los fotogramas RGBA de un fragmento de clip.
struct FrameStream {
    rx: Receiver<Vec<u8>>,
    child: Arc<Mutex<Option<Child>>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    last: Option<Vec<u8>>,
    /// Veces que aún hay que repetir el primer fotograma.
    hold: i64,
    name: String,
    /// Con curva de velocidad: el medio llega entero (a `rate` fotogramas por segundo
    /// del medio desde `start_us`) y se elige el que toca en cada fotograma de salida.
    select: Option<Selector>,
}

struct Selector {
    timing: super::plan::CurveTiming,
    /// Fotogramas por segundo de lo decodificado y número (en el medio) del primero.
    rate: f64,
    first: i64,
    /// Fotogramas del medio recibidos y fotogramas de salida entregados.
    received: i64,
    emitted: i64,
    /// Si FFmpeg ya filtra los que hacen falta: el índice de cada uno de los que llegan.
    kept: Option<Vec<i64>>,
}

/// Más tramos que estos y la expresión de `select` sería demasiado larga para la línea
/// de órdenes: entonces llega todo y se descarta aquí.
const MAX_SELECT_RUNS: usize = 900;

impl Selector {
    /// Índice (en lo decodificado) del fotograma del medio que toca en el fotograma de
    /// salida `n`: el que se ve en su centro, como el `<video>` de la vista previa.
    fn wanted_at(&self, n: i64) -> i64 {
        let us = self.timing.source_us(n as f64 + 0.5);
        ((us / 1e6 * self.rate + 1e-6).floor() as i64 - self.first).max(0)
    }

    fn wanted(&self) -> i64 {
        self.wanted_at(self.emitted)
    }

    /// Índice del último fotograma recibido.
    fn last_index(&self) -> i64 {
        match &self.kept {
            Some(k) => k.get((self.received - 1).max(0) as usize).copied().unwrap_or(i64::MAX),
            None => self.received - 1,
        }
    }

    /// Filtro `select` que deja pasar solo los fotogramas que se van a usar (así no se
    /// escalan ni se copian los que la curva se salta), en tramos seguidos.
    fn select_filter(&mut self, frames: i64) -> Option<String> {
        let mut idx: Vec<i64> = (0..frames).map(|n| self.wanted_at(n)).collect();
        idx.dedup();
        let mut runs: Vec<(i64, i64)> = Vec::new();
        for &i in &idx {
            match runs.last_mut() {
                Some(r) if r.1 + 1 == i => r.1 = i,
                _ => runs.push((i, i)),
            }
        }
        if runs.len() > MAX_SELECT_RUNS {
            return None;
        }
        let expr: Vec<String> = runs.iter().map(|(a, b)| format!("between(n\\,{a}\\,{b})")).collect();
        self.kept = Some(idx);
        Some(format!("select={}", expr.join("+")))
    }
}

/// Filtros comunes tras escalar: volteos y desenfoque.
fn finishing_filters(look: &Look, blur_sigma: f64) -> String {
    let mut f = String::new();
    if look.transform.flip_h {
        f.push_str(",hflip");
    }
    if look.transform.flip_v {
        f.push_str(",vflip");
    }
    if blur_sigma >= 0.3 {
        f.push_str(&format!(",gblur=sigma={blur_sigma:.3}"));
    }
    f
}

impl FrameStream {
    fn spawn(tools: &FfmpegTools, path: &Path, seg: &VideoSegment, size: (u32, u32), rate: Rational, blur_sigma: f64) -> Result<Self> {
        let (w, h) = size;
        let speed = if seg.speed > 0.0 { seg.speed } else { 1.0 };
        let mut seek_us = seg.source_start_us as f64;
        let (timing_vf, frames, select) = match seg.curve {
            Some(timing) => {
                // Todo el medio que recorre el tramo, a su frecuencia (o a la que haga
                // falta en el tramo más rápido si no se conoce). Se empieza un poco antes
                // del primer fotograma para que el corte no se lo salte.
                let src_rate = seg.source_fps.unwrap_or(rate.as_f64() * speed * 4.0).clamp(1.0, 240.0);
                let first = (seg.source_start_us as f64 / 1e6 * src_rate + 1e-6).floor() as i64;
                seek_us = ((first as f64 - 0.25) / src_rate * 1e6).max(0.0);
                let end_us = timing.source_us(seg.frames as f64);
                let frames = ((end_us / 1e6 * src_rate).ceil() as i64 - first + 2).max(1);
                let mut sel = Selector { timing, rate: src_rate, first, received: 0, emitted: 0, kept: None };
                let mut vf = format!("setpts=PTS-STARTPTS,fps={src_rate:.6}");
                let mut frames = frames;
                if let Some(select) = sel.select_filter(seg.frames) {
                    vf = format!("{vf},{select}");
                    frames = sel.kept.as_ref().map_or(frames, |k| k.len() as i64);
                }
                (vf, frames, Some(sel))
            }
            None => (format!("setpts=(PTS-STARTPTS)/{speed:.6},fps={}/{}", rate.num, rate.den), (seg.frames - seg.hold_head).max(1), None),
        };
        let mut cmd = tools.ffmpeg_cmd();
        cmd.args(["-v", "error", "-nostdin"]);
        cmd.args(["-ss", &format!("{:.6}", seek_us / 1e6)]);
        cmd.arg("-i").arg(path);
        cmd.args(["-an", "-sn", "-dn"]);
        let vf = format!("{timing_vf},scale={w}:{h}:flags=bicubic,setsar=1,format=rgba{}", finishing_filters(&seg.look, blur_sigma));
        cmd.args(["-vf", &vf]);
        if select.is_some() {
            // Los fotogramas que `select` quita no se rellenan con copias.
            cmd.args(["-fps_mode", "passthrough"]);
        }
        cmd.args(["-frames:v", &frames.to_string(), "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AstraError::FfmpegMissing
            } else {
                AstraError::Io(e)
            }
        })?;
        let mut stdout = child.stdout.take().expect("stdout");
        let mut stderr_pipe = child.stderr.take().expect("stderr");
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let err_sink = stderr.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr_pipe.read_to_end(&mut buf);
            *err_sink.lock() = buf;
        });
        let frame_len = w as usize * h as usize * 4;
        let (tx, rx) = sync_channel::<Vec<u8>>(3);
        std::thread::spawn(move || loop {
            let mut buf = vec![0u8; frame_len];
            if stdout.read_exact(&mut buf).is_err() || tx.send(buf).is_err() {
                break;
            }
        });
        Ok(Self { rx, child: Arc::new(Mutex::new(Some(child))), stderr, last: None, hold: seg.hold_head, name: file_name(path), select })
    }

    /// Siguiente fotograma; si el medio se acaba antes, repite el último.
    fn next(&mut self, cancel: &CancelToken) -> Result<&[u8]> {
        if let Some(mut sel) = self.select.take() {
            // Se descartan los fotogramas del medio que la curva se salta.
            let want = sel.wanted();
            let mut ended = false;
            while (self.last.is_none() || sel.last_index() < want) && !ended {
                ended = !self.receive(cancel)?;
                if !ended {
                    sel.received += 1;
                }
            }
            sel.emitted += 1;
            self.select = Some(sel);
            return Ok(self.last.as_deref().expect("fotograma"));
        }
        if self.last.is_some() && self.hold > 0 {
            self.hold -= 1;
            return Ok(self.last.as_deref().expect("fotograma"));
        }
        self.receive(cancel)?;
        Ok(self.last.as_deref().expect("fotograma"))
    }

    /// Espera el siguiente fotograma del proceso; `false` si ya no hay más (y había alguno).
    fn receive(&mut self, cancel: &CancelToken) -> Result<bool> {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match self.rx.recv_timeout(Duration::from_millis(50)) {
                Ok(buf) => {
                    self.last = Some(buf);
                    return Ok(true);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if self.last.is_none() {
                        // Esperar a que el hilo de stderr termine de recoger el mensaje.
                        std::thread::sleep(Duration::from_millis(50));
                        let msg = stderr_tail(&self.stderr.lock());
                        return Err(AstraError::Ffmpeg(format!("no se pudo decodificar {}: {msg}", self.name)));
                    }
                    return Ok(false);
                }
                Err(RecvTimeoutError::Timeout) => {
                    cancel.check()?;
                    if Instant::now() > deadline {
                        return Err(AstraError::Timeout(format!("decodificación de {}", self.name)));
                    }
                }
            }
        }
    }
}

impl Drop for FrameStream {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

enum LayerSource {
    Stream(FrameStream),
    /// Imagen fija o texto, ya con color, viñeta, máscara y recorte aplicados. Si una
    /// transición la desenfoca, `pre` guarda la imagen antes de viñeta, máscara y
    /// recorte, que se aplican después del desenfoque (como en la vista previa).
    Still { px: Vec<u8>, pre: Option<Vec<u8>> },
}

struct ActiveLayer {
    seg: VideoSegment,
    source: LayerSource,
    /// Tamaño de la imagen decodificada.
    w: u32,
    h: u32,
    /// Encuadre (antes de la escala del usuario), en píxeles del lienzo.
    base: (f64, f64),
    /// Escala a la que se decodificó (la mayor que alcanza el clip, para que se vea nítido).
    dscale: f64,
    /// Procesado por fotograma (vídeos): clave de color, matriz de color, viñeta y máscara.
    chroma: Option<ChromaParams>,
    /// LUT 3D e intensidad (tras la clave y antes del color).
    lut: Option<(Lut3d, f64)>,
    /// Desenfoque estático tras la clave y la LUT (con ellas no se aplica al decodificar).
    post_blur: f64,
    grade: Option<layer::Grade>,
    vignette: f64,
    mask: crate::timeline::style::Mask,
    crop: Crop,
    /// Aparición progresiva de un texto: cómo y las zonas de sus caracteres.
    reveal: Option<(crate::timeline::style::Reveal, Vec<crate::timeline::style::RevealUnit>)>,
    scratch: Vec<u8>,
    reveal_buf: Vec<u8>,
}

fn decode_still(tools: &FfmpegTools, path: &Path, w: u32, h: u32, look: &Look, blur_sigma: f64, cancel: &CancelToken) -> Result<Vec<u8>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-v", "error", "-nostdin"]);
    cmd.arg("-i").arg(path);
    let vf = format!("scale={w}:{h}:flags=bicubic,setsar=1,format=rgba{}", finishing_filters(look, blur_sigma));
    cmd.args(["-frames:v", "1", "-vf", &vf]);
    cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    let out = run(&mut cmd, cancel, Duration::from_secs(60))?;
    let len = w as usize * h as usize * 4;
    if out.stdout.len() < len {
        return Err(AstraError::Ffmpeg(format!("no se pudo leer la imagen {}", file_name(path))));
    }
    Ok(out.stdout[..len].to_vec())
}

/// Prepara una capa: decodificador (vídeo) o imagen ya procesada (foto, texto).
fn open_layer(tools: &FfmpegTools, seg: VideoSegment, canvas: (u32, u32), rate: Rational, cancel: &CancelToken) -> Result<ActiveLayer> {
    let look = seg.look.clone();
    // Con fotogramas clave de escala se decodifica al tamaño mayor que alcanza
    // (hasta 2,5×: más allá no hay más detalle que ganar y la memoria se dispara).
    let scale = look.transform.scale.max(look.max_scale().min(2.5)).max(0.01);
    let grade = layer::Grade::of(&look.color);
    let vignette = look.color.vignette;
    let decoded = |base: (f64, f64)| -> (u32, u32) {
        (((base.0 * scale).round() as u32).clamp(1, 8192), ((base.1 * scale).round() as u32).clamp(1, 8192))
    };
    let blur_sigma = look.color.blur * canvas.1 as f64 * scale;
    // La imagen ya llega volteada: la máscara y el recorte se definen sobre el clip
    // sin voltear (como en la vista previa, donde se voltean con él).
    let (fh, fv) = (look.transform.flip_h, look.transform.flip_v);
    let mask = look.mask.flipped(fh, fv);
    let crop = look.crop.flipped(fh, fv);
    // La clave de color va antes que todo lo demás (sobre los colores originales);
    // por eso, con croma, el desenfoque se aplica después de la clave y no al decodificar.
    let is_file = matches!(seg.source, VisualSource::File { .. });
    let chroma = if is_file { look.chroma.as_ref().and_then(|k| k.params()) } else { None };
    // La LUT, solo en los clips de un medio (como en la vista previa).
    let lut = match (&seg.lut, is_file) {
        (Some((path, k)), true) if *k > 0.0 => Some((Lut3d::load(path)?, *k)),
        _ => None,
    };
    let (decode_blur, post_blur) = if chroma.is_some() || lut.is_some() { (0.0, blur_sigma) } else { (blur_sigma, 0.0) };
    // ¿Alguna de sus transiciones la desenfoca? Entonces hay que guardar la imagen sin acabar.
    let blurs = |w: Option<crate::render::plan::TransitionWindow>| {
        w.is_some_and(|w| {
            transition_frame(w.kind, 0.5, 1.0).processes_image()
        })
    };
    let keep_pre = blurs(seg.tr_in)
        || blurs(seg.tr_out)
        || look.anim_in.kind.processes_image()
        || look.anim_out.kind.processes_image()
        || look.effect.is_some_and(|e| e.kind.processes_image());
    // Clave, desenfoque tras la clave y color.
    let prepare_still = |px: &mut Vec<u8>, w: u32, h: u32| {
        if let Some(k) = &chroma {
            layer::apply_chroma(px, w, k);
        }
        if let Some((l, k)) = &lut {
            l.apply_rgba(px, *k);
        }
        if chroma.is_some() || lut.is_some() {
            layer::blur_rgba(px, w, h, post_blur);
        }
        if let Some(g) = &grade {
            g.apply(px, w);
        }
    };
    let still = |seg: VideoSegment, mut px: Vec<u8>, w: u32, h: u32, base: (f64, f64)| {
        prepare_still(&mut px, w, h);
        let pre = keep_pre.then(|| px.clone());
        layer::apply_vignette(&mut px, w, h, vignette);
        layer::apply_mask(&mut px, w, h, &mask);
        layer::apply_crop(&mut px, w, h, &crop);
        ActiveLayer { seg, source: LayerSource::Still { px, pre }, w, h, base, dscale: scale, chroma: None, lut: None, post_blur: 0.0, grade: None, vignette, mask, crop, reveal: None, scratch: Vec::new(), reveal_buf: Vec::new() }
    };
    match &seg.source {
        VisualSource::File { path, is_image, display } => {
            let base = layer::fit_size(*display, canvas, look.fit);
            let (w, h) = decoded(base);
            if *is_image {
                let px = decode_still(tools, path, w, h, &look, decode_blur, cancel)?;
                Ok(still(seg, px, w, h, base))
            } else {
                let path = path.clone();
                let stream = FrameStream::spawn(tools, &path, &seg, (w, h), rate, decode_blur)?;
                Ok(ActiveLayer { seg, source: LayerSource::Stream(stream), w, h, base, dscale: scale, chroma, lut, post_blur, grade, vignette, mask, crop, reveal: None, scratch: Vec::new(), reveal_buf: Vec::new() })
            }
        }
        VisualSource::Fill(fill) => {
            // Del tamaño del cuadro (a la escala a la que se va a dibujar).
            let base = (canvas.0 as f64, canvas.1 as f64);
            let (w, h) = decoded(base);
            let mut px = render_fill(fill, w, h);
            layer::flip(&mut px, w, h, look.transform.flip_h, look.transform.flip_v);
            layer::blur_rgba(&mut px, w, h, blur_sigma);
            Ok(still(seg, px, w, h, base))
        }
        VisualSource::Text(spec) => {
            // Se rasteriza ya a la escala final para que el texto quede nítido.
            let img = text::render_text(spec, ((canvas.1 as f64) * scale).round().max(1.0) as u32);
            let (w, h) = (img.width, img.height);
            let mut px = img.rgba;
            layer::flip(&mut px, w, h, look.transform.flip_h, look.transform.flip_v);
            layer::blur_rgba(&mut px, w, h, blur_sigma);
            let base = (w as f64 / scale, h as f64 / scale);
            let reveal = spec.reveal;
            // Las zonas se calculan sin voltear: si el texto se voltea, ellas también.
            let units: Vec<_> = img
                .units
                .iter()
                .map(|u| {
                    let mut u = *u;
                    if look.transform.flip_h {
                        (u.x0, u.x1) = (1.0 - u.x1, 1.0 - u.x0);
                    }
                    if look.transform.flip_v {
                        (u.y0, u.y1) = (1.0 - u.y1, 1.0 - u.y0);
                    }
                    u
                })
                .collect();
            let mut layer = still(seg, px, w, h, base);
            if !reveal.is_none() {
                layer.reveal = Some((reveal, units));
            }
            Ok(layer)
        }
    }
}

/// Imagen RGBA de un fondo de color o degradado (interpolación en sRGB, como CSS).
fn render_fill(fill: &crate::timeline::style::Fill, w: u32, h: u32) -> Vec<u8> {
    use crate::timeline::style::{parse_hex, FillKind};
    let a = parse_hex(&fill.color).unwrap_or([0.0; 3]);
    let b = parse_hex(&fill.color2).unwrap_or(a);
    let mut px = vec![255u8; w as usize * h as usize * 4];
    let (fw, fh) = (w as f64, h as f64);
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % w as usize) as f64 + 0.5, (i / w as usize) as f64 + 0.5);
        let t = if fill.kind == FillKind::Solid { 0.0 } else { fill.t_at(x, y, fw, fh) };
        for c in 0..3 {
            p[c] = ((a[c] + (b[c] - a[c]) * t) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    px
}

/// Dibuja una capa en el fotograma `f` (relativo al rango).
fn draw_layer(canvas: &mut Canvas, layer: &mut ActiveLayer, f: Frame, cancel: &CancelToken) -> Result<()> {
    let (cw, ch) = (canvas.width as f64, canvas.height as f64);
    let aspect = cw / ch;
    let s = &layer.seg;
    let look = &s.look;
    let local = (f - s.clip_start) as f64;
    let mut st = animate(local, s.clip_duration as f64, look.fade_in, look.fade_out, look.anim_in, look.anim_out);
    if let Some(e) = look.effect {
        e.apply(&mut st, (local + 0.5) / s.fps);
    }
    let tf = look.transform_at(local);
    let mut opacity = look.opacity_at(local) * st.opacity;
    let (mut dx, mut dy, mut k) = (st.dx, st.dy, st.scale);
    // Las animaciones de entrada y salida usan las mismas piezas que las transiciones.
    let mut rot = st.rotation;
    let (mut blur_out, mut blur_in) = (0.0, 0.0);
    // Estirado, desenfoque de movimiento y separación de colores.
    let (mut sx, mut sy) = st.stretch;
    let (mut mbx, mut mby) = st.motion_blur;
    let mut rgb = st.rgb_split;
    let mut glows = Vec::new();
    let mut clip = None;
    let mut circle = None;
    let mut polys = None;
    let mut soft = None;
    let mut dip = None;
    if let Some(p) = s.tr_out.and_then(|w| w.progress(f).map(|p| (w.kind, p))) {
        let t = transition_frame(p.0, p.1, aspect);
        opacity *= t.out_opacity;
        dx += t.out_offset.0;
        dy += t.out_offset.1;
        k *= t.out_scale;
        rot += t.out_rotation;
        blur_out = t.out_blur;
        sx *= t.out_stretch.0;
        sy *= t.out_stretch.1;
        mbx = mbx.hypot(t.out_motion_blur.0);
        mby = mby.hypot(t.out_motion_blur.1);
        rgb += t.out_rgb_split;
        dip = t.dip;
    }
    if let Some(p) = s.tr_in.and_then(|w| w.progress(f).map(|p| (w.kind, p))) {
        let t = transition_frame(p.0, p.1, aspect);
        opacity *= t.in_opacity;
        dx += t.in_offset.0;
        dy += t.in_offset.1;
        k *= t.in_scale;
        rot += t.in_rotation;
        blur_in = t.in_blur;
        sx *= t.in_stretch.0;
        sy *= t.in_stretch.1;
        mbx = mbx.hypot(t.in_motion_blur.0);
        mby = mby.hypot(t.in_motion_blur.1);
        rgb += t.in_rgb_split;
        glows = t.glows;
        let (x0, y0, x1, y1) = t.in_rect;
        if (x0, y0, x1, y1) != (0.0, 0.0, 1.0, 1.0) {
            clip = Some((x0 * cw, y0 * ch, x1 * cw, y1 * ch));
        }
        if let Some(r) = t.in_iris {
            circle = Some((cw / 2.0, ch / 2.0, r * (cw * cw + ch * ch).sqrt() / 2.0));
        }
        polys = t.in_polys.map(|ps| ps.into_iter().map(|poly| poly.into_iter().map(|(x, y)| (x * cw, y * ch)).collect()).collect());
        soft = t.in_soft;
        if t.flash.is_some() {
            dip = t.flash;
        }
    }
    let scale = tf.scale * k;
    let placement = Placement {
        cx: cw / 2.0 + (tf.x + dx) * cw,
        cy: ch / 2.0 + (tf.y + dy) * ch,
        w: layer.base.0 * scale * sx,
        h: layer.base.1 * scale * sy,
        rotation: tf.rotation + rot,
        opacity,
        clip,
        circle,
        polys,
        soft,
        blend: look.blend,
    };
    // Desenfoque de la transición, en píxeles de la capa decodificada (como el estático).
    let tr_blur = (blur_out * blur_out + blur_in * blur_in + st.blur * st.blur).sqrt();
    let (sigma_x, sigma_y) = (tr_blur.hypot(mbx) * ch * layer.dscale, tr_blur.hypot(mby) * ch * layer.dscale);
    let sigma = sigma_x.max(sigma_y);
    // Separación de colores en píxeles de la capa decodificada (del ancho del cuadro).
    let rgb_px = rgb * cw * layer.dscale;
    let effects = sigma >= 0.3 || rgb_px.abs() >= 0.5;
    let (w, h) = (layer.w, layer.h);
    let local_frame = (f - layer.seg.clip_start) as f64;
    let ActiveLayer { source, chroma, lut, post_blur, grade, vignette, mask, crop, reveal, scratch, reveal_buf, .. } = layer;
    // Aparición progresiva del texto: solo las zonas de los caracteres que ya se ven.
    let rects = reveal.as_ref().and_then(|(r, units)| r.progress(local_frame).map(|p| crate::timeline::style::reveal_rects(units, r.kind, p)));
    // Orden de acabado (igual que la vista previa): clave → LUT → color → desenfoque de la
    // transición → separación de colores → viñeta → máscara → recorte.
    let finish = |buf: &mut Vec<u8>| {
        layer::blur_rgba_xy(buf, w, h, sigma_x, sigma_y);
        layer::rgb_split(buf, w, h, rgb_px);
        layer::apply_vignette(buf, w, h, *vignette);
        layer::apply_mask(buf, w, h, mask);
        layer::apply_crop(buf, w, h, crop);
    };
    if opacity > 0.0 {
        match source {
            LayerSource::Still { px, pre } => {
                let src: &[u8] = match pre {
                    Some(pre) if effects => {
                        scratch.clear();
                        scratch.extend_from_slice(pre);
                        finish(scratch);
                        scratch
                    }
                    _ => px,
                };
                if let Some(rects) = &rects {
                    layer::keep_rects(reveal_buf, src, w, h, rects);
                    layer::draw(canvas, reveal_buf, w, h, &placement);
                } else {
                    layer::draw(canvas, src, w, h, &placement);
                }
            }
            LayerSource::Stream(stream) => {
                let px = stream.next(cancel)?;
                if chroma.is_some() || lut.is_some() || grade.is_some() || *vignette > 0.0 || !mask.is_none() || !crop.is_none() || effects {
                    scratch.clear();
                    scratch.extend_from_slice(px);
                    if let Some(k) = chroma {
                        layer::apply_chroma(scratch, w, k);
                    }
                    if let Some((l, k)) = lut {
                        l.apply_rgba(scratch, *k);
                    }
                    if chroma.is_some() || lut.is_some() {
                        layer::blur_rgba(scratch, w, h, *post_blur);
                    }
                    if let Some(g) = grade {
                        g.apply(scratch, w);
                    }
                    finish(scratch);
                    layer::draw(canvas, scratch, w, h, &placement);
                } else {
                    layer::draw(canvas, px, w, h, &placement);
                }
            }
        }
    } else if let LayerSource::Stream(stream) = source {
        // Invisible en este fotograma, pero el decodificador debe seguir al ritmo.
        stream.next(cancel)?;
    }
    if let Some((color, alpha)) = dip {
        layer::fill(canvas, color, alpha);
    }
    for g in &glows {
        layer::glow(canvas, g);
    }
    Ok(())
}

/// Proceso codificador: recibe fotogramas RGBA por stdin y el audio mezclado de un archivo.
struct Encoder {
    child: Option<Child>,
    tx: Option<SyncSender<Vec<u8>>>,
    writer: Option<JoinHandle<std::io::Result<()>>>,
    recycle: Receiver<Vec<u8>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl Encoder {
    fn spawn(tools: &FfmpegTools, spec: &ExportSpec, mix: &Path, output: &Path) -> Result<Self> {
        let encoder = spec.video_encoder.as_deref().ok_or_else(|| AstraError::InvalidInput("falta el codificador de vídeo".into()))?;
        let mut cmd = tools.ffmpeg_cmd();
        cmd.args(["-v", "error", "-y"]);
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", spec.width, spec.height)]);
        cmd.args(["-framerate", &format!("{}/{}", spec.rate.num, spec.rate.den), "-i", "pipe:0"]);
        cmd.args(raw_audio_input(spec, mix));
        cmd.args(["-map", "0:v:0", "-map", "1:a:0"]);
        cmd.args(video_args(spec.format, encoder, spec.width, spec.height, spec.rate, spec.quality));
        cmd.args(audio_args(spec.format, spec.quality, spec.sample_rate, spec.channels));
        cmd.args(container_args(spec.format));
        cmd.arg(output);
        cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        log::info!("Exportando con {encoder}: {:?}", cmd.get_args().collect::<Vec<_>>());
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AstraError::FfmpegMissing
            } else {
                AstraError::Io(e)
            }
        })?;
        let mut stdin: ChildStdin = child.stdin.take().expect("stdin");
        let mut stderr_pipe = child.stderr.take().expect("stderr");
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let sink = stderr.clone();
        let stderr_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr_pipe.read_to_end(&mut buf);
            *sink.lock() = buf;
        });
        let (tx, rx) = sync_channel::<Vec<u8>>(3);
        let (recycle_tx, recycle) = sync_channel::<Vec<u8>>(4);
        let writer = std::thread::spawn(move || -> std::io::Result<()> {
            for buf in rx {
                stdin.write_all(&buf)?;
                let _ = recycle_tx.try_send(buf);
            }
            stdin.flush()?;
            Ok(())
        });
        Ok(Self { child: Some(child), tx: Some(tx), writer: Some(writer), recycle, stderr, stderr_thread: Some(stderr_thread) })
    }

    fn buffer(&self) -> Vec<u8> {
        self.recycle.try_recv().unwrap_or_default()
    }

    fn failure(&mut self) -> AstraError {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
        AstraError::Ffmpeg(stderr_tail(&self.stderr.lock()))
    }

    fn write(&mut self, frame: Vec<u8>) -> Result<()> {
        let tx = self.tx.as_ref().expect("codificador abierto");
        if tx.send(frame).is_err() {
            return Err(self.failure());
        }
        Ok(())
    }

    fn finish(mut self, cancel: &CancelToken) -> Result<()> {
        drop(self.tx.take());
        let written = self.writer.take().map(|w| w.join());
        if !matches!(written, Some(Ok(Ok(())))) {
            return Err(self.failure());
        }
        let mut child = self.child.take().expect("proceso");
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if cancel.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AstraError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
        if !status.success() {
            return Err(AstraError::Ffmpeg(stderr_tail(&self.stderr.lock())));
        }
        Ok(())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Compone un único fotograma (el primero de `plan`) y devuelve sus píxeles RGBA.
pub fn render_still(tools: &FfmpegTools, plan: &RenderPlan, size: (u32, u32), rate: Rational, cancel: &CancelToken) -> Result<Vec<u8>> {
    let mut canvas = Canvas::new(size.0, size.1);
    let mut layers: Vec<ActiveLayer> = Vec::new();
    for seg in plan.video.iter().filter(|s| s.out_start == 0 && s.frames > 0) {
        layers.push(open_layer(tools, seg.clone(), size, rate, cancel)?);
    }
    layers.sort_by_key(|l| l.seg.z);
    for layer in layers.iter_mut() {
        draw_layer(&mut canvas, layer, 0, cancel)?;
    }
    Ok(canvas.data)
}

fn render_video(tools: &FfmpegTools, spec: &ExportSpec, mix: &Path, output: &Path, cancel: &CancelToken, progress: &dyn Fn(i64)) -> Result<()> {
    let total = spec.plan.range.len();
    let canvas_size = (spec.width, spec.height);
    let mut encoder = Encoder::spawn(tools, spec, mix, output)?;
    let segments = &spec.plan.video;
    let mut order: Vec<usize> = (0..segments.len()).collect();
    order.sort_by_key(|&i| segments[i].out_start);
    let mut next = 0usize;
    let mut active: Vec<ActiveLayer> = Vec::new();

    for f in 0..total {
        cancel.check()?;
        // Arranca con antelación los clips que van a empezar.
        while next < order.len() && segments[order[next]].out_start <= f + PREFETCH_FRAMES {
            let seg = segments[order[next]].clone();
            active.push(open_layer(tools, seg, canvas_size, spec.rate, cancel)?);
            active.sort_by_key(|l| l.seg.z);
            next += 1;
        }
        let mut canvas = Canvas::from_buffer(spec.width, spec.height, encoder.buffer());
        for layer in active.iter_mut() {
            let s = &layer.seg;
            if f < s.out_start || f >= s.out_start + s.frames {
                continue;
            }
            draw_layer(&mut canvas, layer, f, cancel)?;
        }
        // Los clips terminados liberan su proceso de inmediato.
        active.retain(|l| f + 1 < l.seg.out_start + l.seg.frames);
        encoder.write(canvas.data)?;
        progress(f + 1);
    }
    drop(active);
    encoder.finish(cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve_selector(preset: crate::timeline::speed::SpeedPreset, speed: f64) -> Selector {
        use crate::timeline::{speed::SpeedCurve, TimeBase};
        let timing = super::super::plan::CurveTiming { curve: SpeedCurve::new(preset), tb: TimeBase::new(Rational::integer(30)), source_in_us: 0, duration: 90, speed, clip_offset: 0 };
        Selector { timing, rate: 30.0, first: 0, received: 0, emitted: 0, kept: None }
    }

    #[test]
    fn varispeed_keeps_a_tone_clean_when_speeding_up() {
        use crate::timeline::{speed::SpeedCurve, speed::SpeedPreset, TimeBase};
        // En su primer 42 %, «Salto» va a velocidad constante: 1,3× con esta media.
        let area = 0.42 + 2.0 * 0.08 * 2.5 + 0.42;
        let timing = super::super::plan::CurveTiming { curve: SpeedCurve::new(SpeedPreset::JumpCut), tb: TimeBase::new(Rational::integer(30)), source_in_us: 0, duration: 300, speed: 1.3 * area, clip_offset: 0 };
        let sr = 48_000.0;
        let src: Vec<f32> = (0..96_000).map(|i| (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sr).sin() as f32).collect();
        let mut v = Varispeed { timing, start_us: 0, channels: 1, sample_rate: sr, frames_per_sample: 30.0 / sr, src: Vec::new(), base: 0, done: 0 };
        let mut out = Vec::new();
        let mut all = Vec::new();
        for chunk in src.chunks(4096) {
            v.push(chunk, &mut out);
            all.extend_from_slice(&out);
        }
        // Medio segundo a 1300 Hz: se ajusta la mejor senoide y se mide lo que sobra.
        let s = &all[2_000..26_000];
        let w = 2.0 * std::f64::consts::PI * 1300.0 / sr;
        let (mut c, mut sn) = (0.0, 0.0);
        for (i, &x) in s.iter().enumerate() {
            c += x as f64 * (w * i as f64).cos();
            sn += x as f64 * (w * i as f64).sin();
        }
        let (c, sn) = (2.0 * c / s.len() as f64, 2.0 * sn / s.len() as f64);
        let (mut sig, mut err) = (0.0, 0.0);
        for (i, &x) in s.iter().enumerate() {
            let fit = c * (w * i as f64).cos() + sn * (w * i as f64).sin();
            sig += fit * fit;
            err += (x as f64 - fit).powi(2);
        }
        let snr = 10.0 * (sig / err).log10();
        assert!(snr > 40.0, "relación señal/ruido {snr:.1} dB");
    }

    #[test]
    fn curved_clips_only_decode_the_frames_they_show() {
        use crate::timeline::speed::SpeedPreset;
        let mut sel = curve_selector(SpeedPreset::Bullet, 1.0);
        let f = sel.select_filter(90).unwrap();
        let kept = sel.kept.clone().unwrap();
        // Cada fotograma de salida encuentra el suyo entre los que llegan, en orden.
        assert!(kept.windows(2).all(|w| w[0] < w[1]));
        for n in 0..90 {
            assert!(kept.contains(&sel.wanted_at(n)));
        }
        // En el tramo lento se repiten (menos fotogramas que de salida) y van en tramos seguidos.
        assert!(kept.len() < 90 && f.starts_with("select=between(n\\,"), "{f}");
        // Acelerado (de media 12×) se salta la mayoría de los fotogramas del medio.
        let mut fast = curve_selector(SpeedPreset::SpeedUp, 12.0);
        fast.select_filter(90).unwrap();
        let k = fast.kept.unwrap();
        assert!(k.len() <= 90 && *k.last().unwrap() > 900, "{} fotogramas, último {}", k.len(), k.last().unwrap());
    }

    #[test]
    fn samples_and_tempo_are_exact() {
        assert_eq!(frames_to_samples(30, Rational::integer(30), 48000), 48000);
        assert_eq!(frames_to_samples(30000, Rational { num: 30000, den: 1001 }, 48000), 48_048_000);
        assert_eq!(atempo_chain(1.0), None);
        assert_eq!(atempo_chain(4.0).unwrap(), "atempo=2.0,atempo=2.000000");
        assert_eq!(atempo_chain(0.25).unwrap(), "atempo=0.5,atempo=0.500000");
    }

    #[test]
    fn mix_file_adds_with_gain_and_clips_at_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("m.f32");
        let mut m = MixFile::create(&p, 4, 2).unwrap();
        m.add(1, &[0.5, 0.5, 0.25, 0.25], 1.0).unwrap();
        m.add(2, &[0.5, 0.5, 1.0, 1.0, 9.0, 9.0], 2.0).unwrap(); // lo que sobra se ignora
        drop(m);
        let bytes = std::fs::read(&p).unwrap();
        let v: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        assert_eq!(v, vec![0.0, 0.0, 0.5, 0.5, 1.25, 1.25, 2.0, 2.0]);
    }

    #[test]
    fn temp_output_sits_next_to_the_final_file() {
        let t = temp_output_path(Path::new("/x/Mi vídeo.mp4"));
        assert_eq!(t, PathBuf::from("/x/.Mi vídeo.astra-parcial.mp4"));
    }
}
