//! Procesado de un tramo de un medio en un archivo nuevo («renderizar en su
//! sitio»): invertir y reducir ruido. El original nunca se toca; el resultado
//! es un medio más del proyecto, que se ve y se exporta igual que cualquier otro.

use crate::cancel::CancelToken;
use crate::ffmpeg::{self, FfmpegTools};
use crate::{AstraError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Qué se hace con el tramo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ClipProcess {
    /// Al revés (imagen y sonido).
    Reverse,
    /// Quita el ruido de fondo constante (zumbido, siseo, aire acondicionado…).
    Denoise { strength: DenoiseStrength },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DenoiseStrength {
    Light,
    Medium,
    Strong,
}

impl DenoiseStrength {
    /// Reducción del ruido en dB (`nr` de `afftdn`).
    pub fn reduction_db(self) -> f64 {
        match self {
            Self::Light => 12.0,
            Self::Medium => 20.0,
            Self::Strong => 30.0,
        }
    }
}

/// Filtro de reducción de ruido para un nivel de ruido de fondo medido (dBFS RMS).
///
/// `afftdn` solo trata lo que queda por debajo de su suelo de ruido (`nf`), así que
/// se coloca un poco por encima del ruido medido; la voz o la música, más fuertes,
/// pasan intactas.
pub fn denoise_filter(strength: DenoiseStrength, noise_floor_db: Option<f64>) -> String {
    let nf = noise_floor_db.map_or(-50.0, |n| n + 5.0).clamp(-80.0, -20.0);
    format!("afftdn=nr={}:nf={nf:.1}", strength.reduction_db())
}

/// Tramo de un medio que se procesa (en microsegundos del archivo).
#[derive(Debug, Clone)]
pub struct Span<'a> {
    pub path: &'a Path,
    pub start_us: i64,
    pub dur_us: i64,
    pub has_video: bool,
    pub has_audio: bool,
    /// Frecuencia de la imagen (fotogramas por segundo), para trocear al invertir.
    pub fps: f64,
    /// La imagen no llega a intervalos regulares (se pasa a `fps` constantes al invertir).
    pub variable_frame_rate: bool,
    /// Tamaño de la imagen (para decidir cuánto cabe en memoria al invertir).
    pub size: (u32, u32),
    /// Duración de cada trozo de sonido al invertir (normalmente [`AUDIO_CHUNK_US`]).
    pub audio_chunk_us: i64,
}

/// Extensión del archivo resultante: MOV (ProRes + PCM) con imagen, WAV sin ella.
pub fn output_extension(has_video: bool) -> &'static str {
    if has_video {
        "mov"
    } else {
        "wav"
    }
}

fn secs(us: i64) -> String {
    format!("{:.6}", us.max(0) as f64 / 1e6)
}

fn timeout_for(dur_us: i64) -> Duration {
    Duration::from_secs_f64(dur_us as f64 / 1e6 * 20.0 + 300.0)
}

fn base_cmd(tools: &FfmpegTools) -> Command {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-v", "error", "-y", "-nostdin"]);
    cmd
}

/// Códecs de salida: intermedios sin apenas pérdida, que FFmpeg siempre incluye.
fn video_codec(cmd: &mut Command) {
    cmd.args(["-c:v", "prores_ks", "-profile:v", "2", "-pix_fmt", "yuv422p10le", "-vendor", "apl0"]);
}
fn audio_codec(cmd: &mut Command) {
    cmd.args(["-c:a", "pcm_s16le"]);
}

fn run(cmd: &mut Command, cancel: &CancelToken, dur_us: i64) -> Result<()> {
    ffmpeg::run(cmd, cancel, timeout_for(dur_us))?;
    Ok(())
}

/// Duración de cada trozo de sonido al invertir (unos 46 MB en estéreo a 48 kHz).
pub const AUDIO_CHUNK_US: i64 = 120_000_000;

/// Fotogramas por trozo al invertir: la inversión guarda en memoria todos los
/// fotogramas del trozo, así que se limita a unos 400 MB.
pub fn reverse_chunk_frames(size: (u32, u32)) -> i64 {
    let bytes = (size.0.max(16) as f64) * (size.1.max(16) as f64) * 3.0;
    ((400e6 / bytes) as i64).clamp(8, 120)
}

/// Invierte el tramo en `dest`. La imagen se invierte por trozos (en orden
/// inverso) para no agotar la memoria; el sonido, de una vez.
pub fn reverse<P: FnMut(f64)>(tools: &FfmpegTools, span: &Span<'_>, dest: &Path, cancel: &CancelToken, mut progress: P) -> Result<()> {
    let work = work_dir(dest)?;
    let result = (|| -> Result<()> {
        let mut parts: Vec<PathBuf> = Vec::new();
        if span.has_video {
            let fps = if span.fps.is_finite() && span.fps > 0.0 { span.fps } else { 30.0 };
            let frames = ((span.dur_us as f64 / 1e6) * fps).round().max(1.0) as i64;
            let per = reverse_chunk_frames(span.size);
            let chunks = (frames + per - 1) / per;
            let frame_us = |f: i64| span.start_us + ((f as f64) * 1e6 / fps).round() as i64;
            // El último trozo va primero.
            for (k, i) in (0..chunks).rev().enumerate() {
                cancel.check()?;
                let (a, b) = (i * per, ((i + 1) * per).min(frames));
                let part = work.join(format!("v{k:05}.mov"));
                let mut cmd = base_cmd(tools);
                // La duración va ANTES de `-i`: así solo se lee el trozo (como opción de
                // salida, la inversión recibiría todo lo que queda hasta el final).
                let filter = if span.variable_frame_rate {
                    // Frecuencia variable: primero a fotogramas regulares (exactamente los del trozo).
                    let extra = (1e6 / fps).round() as i64;
                    cmd.args(["-ss", &secs(frame_us(a)), "-t", &secs(frame_us(b) - frame_us(a) + extra), "-i"]).arg(span.path);
                    format!("fps={fps:.6},trim=end_frame={},reverse,setpts=N/({fps:.6}*TB)", b - a)
                } else {
                    // Medio fotograma antes: así el primer fotograma entra seguro y el
                    // siguiente trozo no lo repite (las marcas de tiempo no son exactas).
                    let half = (5e5 / fps).round() as i64;
                    cmd.args(["-ss", &secs(frame_us(a) - half), "-t", &secs(frame_us(b) - frame_us(a)), "-i"]).arg(span.path);
                    format!("reverse,setpts=N/({fps:.6}*TB)")
                };
                // Marcas de tiempo regulares desde cero en cada trozo, sin que FFmpeg
                // duplique fotogramas para «rellenar» (se unen después tal cual).
                cmd.args(["-map", "0:v:0", "-an", "-sn", "-dn", "-fps_mode", "passthrough", "-vf"]).arg(filter);
                video_codec(&mut cmd);
                cmd.args(["-f", "mov"]).arg(&part);
                run(&mut cmd, cancel, frame_us(b) - frame_us(a))?;
                parts.push(part);
                progress((k + 1) as f64 / (chunks + 1) as f64);
            }
        }
        let audio = work.join("a.wav");
        if span.has_audio {
            // También por trozos (la inversión guarda en memoria todo lo que invierte).
            let per = span.audio_chunk_us.max(100_000);
            let chunks = (span.dur_us + per - 1) / per;
            let mut aparts = Vec::new();
            for (k, i) in (0..chunks).rev().enumerate() {
                cancel.check()?;
                let a = span.start_us + i * per;
                let d = (span.start_us + span.dur_us).min(a + per) - a;
                let part = work.join(format!("a{k:05}.wav"));
                let mut cmd = base_cmd(tools);
                cmd.args(["-ss", &secs(a), "-t", &secs(d), "-i"]).arg(span.path);
                // Con la duración exacta del trozo: si el sonido acaba un poco antes que el
                // archivo (pasa con AAC u Opus), se completa con silencio antes de invertir.
                cmd.args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af", &format!("asetpts=N/SR/TB,apad=whole_dur={},areverse", secs(d)), "-t", &secs(d)]);
                audio_codec(&mut cmd);
                cmd.args(["-f", "wav"]).arg(&part);
                run(&mut cmd, cancel, d)?;
                aparts.push(part);
            }
            let list = work.join("audio.txt");
            std::fs::write(&list, aparts.iter().map(|p| format!("file '{}'\n", concat_escape(p))).collect::<String>())?;
            let mut cmd = base_cmd(tools);
            cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-c", "copy", "-f", "wav"]).arg(&audio);
            run(&mut cmd, cancel, span.dur_us)?;
        }
        let temp = temp_sibling(dest);
        let mut cmd = base_cmd(tools);
        if span.has_video {
            let list = work.join("partes.txt");
            let body: String = parts.iter().map(|p| format!("file '{}'\n", concat_escape(p))).collect();
            std::fs::write(&list, body)?;
            cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&list);
            if span.has_audio {
                cmd.arg("-i").arg(&audio).args(["-map", "0:v:0", "-map", "1:a:0"]);
            }
            cmd.args(["-c", "copy", "-f", "mov"]);
        } else {
            cmd.arg("-i").arg(&audio).args(["-c", "copy", "-f", "wav"]);
        }
        cmd.arg(&temp);
        if let Err(e) = run(&mut cmd, cancel, span.dur_us) {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
        finish(&temp, dest)?;
        progress(1.0);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Copia el tramo con el sonido limpio en `dest` (WAV).
pub fn denoise<P: FnMut(f64)>(tools: &FfmpegTools, span: &Span<'_>, strength: DenoiseStrength, dest: &Path, cancel: &CancelToken, mut progress: P) -> Result<()> {
    if !span.has_audio {
        return Err(AstraError::InvalidInput("Este clip no tiene sonido.".into()));
    }
    let floor = crate::analysis::noise_floor(tools, span.path, span.start_us, span.dur_us, cancel)?;
    progress(0.3);
    let temp = temp_sibling(dest);
    let mut cmd = base_cmd(tools);
    cmd.args(["-ss", &secs(span.start_us), "-t", &secs(span.dur_us), "-i"]).arg(span.path);
    // Con la duración exacta del tramo (se completa con silencio si el sonido acaba antes).
    // (Marcas de tiempo desde cero: si no, el desfase inicial de AAC u Opus acorta la salida.)
    let filter = format!("asetpts=N/SR/TB,{},apad=whole_dur={}", denoise_filter(strength, floor), secs(span.dur_us));
    cmd.args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af", &filter, "-t", &secs(span.dur_us)]);
    audio_codec(&mut cmd);
    cmd.args(["-f", "wav"]).arg(&temp);
    if let Err(e) = run(&mut cmd, cancel, span.dur_us) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    finish(&temp, dest)?;
    progress(1.0);
    Ok(())
}

/// Ruta para la lista de `concat` (comillas simples escapadas como pide FFmpeg).
fn concat_escape(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "'\\''")
}

fn work_dir(dest: &Path) -> Result<PathBuf> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = dest.with_file_name(format!(".{name}.{}.trabajo", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn temp_sibling(dest: &Path) -> PathBuf {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = dest.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    dest.with_file_name(format!(".{name}.{}.part.{ext}", uuid::Uuid::new_v4().simple()))
}

fn finish(temp: &Path, dest: &Path) -> Result<()> {
    if !temp.is_file() || std::fs::metadata(temp)?.len() == 0 {
        let _ = std::fs::remove_file(temp);
        return Err(AstraError::Ffmpeg("FFmpeg no generó el archivo esperado".into()));
    }
    std::fs::rename(temp, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denoise_sits_just_above_the_measured_noise() {
        assert_eq!(denoise_filter(DenoiseStrength::Medium, Some(-35.0)), "afftdn=nr=20:nf=-30.0");
        // Fuera del rango que admite `afftdn`, o sin medida.
        assert_eq!(denoise_filter(DenoiseStrength::Light, Some(-120.0)), "afftdn=nr=12:nf=-80.0");
        assert_eq!(denoise_filter(DenoiseStrength::Strong, Some(-3.0)), "afftdn=nr=30:nf=-20.0");
        assert_eq!(denoise_filter(DenoiseStrength::Light, None), "afftdn=nr=12:nf=-50.0");
    }

    #[test]
    fn reverse_chunks_fit_in_memory() {
        assert_eq!(reverse_chunk_frames((320, 180)), 120);
        let hd = reverse_chunk_frames((1920, 1080));
        assert!(hd * 1920 * 1080 * 3 <= 400_000_000 && hd >= 60);
        assert_eq!(reverse_chunk_frames((7680, 4320)), 8);
    }

    #[test]
    fn concat_paths_escape_quotes() {
        assert_eq!(concat_escape(Path::new("/a/it's.mov")), "/a/it'\\''s.mov");
    }
}
