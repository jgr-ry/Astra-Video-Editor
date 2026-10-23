//! Recursos derivados de cada medio: miniaturas, formas de onda y proxies.
//!
//! Se guardan en la caché de la aplicación, nombrados por la huella del archivo,
//! de modo que se comparten entre proyectos y nunca tocan el original. Cada
//! archivo se escribe primero con un nombre temporal y se renombra al terminar:
//! un trabajo cancelado o fallido no deja recursos a medias.

use super::{Fingerprint, MediaInfo, MediaKind};
use crate::cancel::CancelToken;
use crate::ffmpeg::{self, FfmpegTools, ProxyEncoder};
use crate::{AstraError, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Anchura de las miniaturas de la biblioteca (alta densidad incluida).
pub const THUMBNAIL_WIDTH: u32 = 480;
/// Pares (mínimo, máximo) por segundo en las formas de onda.
pub const WAVEFORM_PEAKS_PER_SECOND: u32 = 100;
const WAVEFORM_SAMPLE_RATE: u32 = 8000;
const WAVEFORM_MAGIC: &[u8; 4] = b"AWF1";
/// Altura de cada fotograma de la tira de la línea de tiempo.
pub const FILMSTRIP_TILE_HEIGHT: u32 = 72;
/// Máximo de fotogramas en la tira.
pub const FILMSTRIP_MAX_TILES: u32 = 48;
/// Altura máxima de los proxies de previsualización.
pub const PROXY_MAX_HEIGHT: u32 = 720;

/// Carpetas de la caché de recursos derivados.
#[derive(Debug, Clone)]
pub struct CacheDirs {
    pub root: PathBuf,
}

impl CacheDirs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn thumbnails(&self) -> PathBuf {
        self.root.join("thumbnails")
    }

    pub fn waveforms(&self) -> PathBuf {
        self.root.join("waveforms")
    }

    pub fn proxies(&self) -> PathBuf {
        self.root.join("proxies")
    }

    pub fn filmstrips(&self) -> PathBuf {
        self.root.join("filmstrips")
    }

    /// Textos rasterizados para la vista previa.
    pub fn texts(&self) -> PathBuf {
        self.root.join("texts")
    }

    pub fn filmstrip_path(&self, fp: &Fingerprint) -> PathBuf {
        self.filmstrips().join(format!("{}.jpg", fp.cache_key()))
    }

    pub fn thumbnail_path(&self, fp: &Fingerprint) -> PathBuf {
        self.thumbnails().join(format!("{}.jpg", fp.cache_key()))
    }

    pub fn waveform_path(&self, fp: &Fingerprint) -> PathBuf {
        self.waveforms().join(format!("{}.awf", fp.cache_key()))
    }

    /// Ruta del proxy existente, sea cual sea su contenedor.
    pub fn existing_proxy(&self, fp: &Fingerprint) -> Option<PathBuf> {
        ["mp4", "webm", "m4a", "png"]
            .iter()
            .map(|ext| self.proxies().join(format!("{}.{ext}", fp.cache_key())))
            .find(|p| p.is_file())
    }

    /// Tamaño total de la caché en bytes.
    pub fn size_bytes(&self) -> u64 {
        dir_size(&self.root)
    }

    /// Borra toda la caché. Los recursos se regeneran cuando hagan falta.
    pub fn clear(&self) -> Result<()> {
        if self.root.exists() {
            std::fs::remove_dir_all(&self.root)?;
        }
        Ok(())
    }
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Ruta temporal junto al destino, para escribir y renombrar al final.
fn temp_sibling(dest: &Path) -> PathBuf {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dest.with_file_name(format!(".{name}.{}.part", uuid::Uuid::new_v4().simple()))
}

fn finish(temp: &Path, dest: &Path) -> Result<()> {
    if !temp.is_file() || std::fs::metadata(temp)?.len() == 0 {
        let _ = std::fs::remove_file(temp);
        return Err(AstraError::Ffmpeg("FFmpeg no generó el archivo esperado".into()));
    }
    std::fs::rename(temp, dest)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Miniaturas
// ---------------------------------------------------------------------------

/// Genera la miniatura de un vídeo (fotograma al 10 % de la duración) o de una imagen.
pub fn generate_thumbnail(
    tools: &FfmpegTools,
    source: &Path,
    kind: MediaKind,
    info: &MediaInfo,
    dest: &Path,
    cancel: &CancelToken,
) -> Result<()> {
    if kind == MediaKind::Audio {
        return Err(AstraError::InvalidInput("los archivos de audio no tienen miniatura".into()));
    }
    std::fs::create_dir_all(dest.parent().expect("ruta con carpeta"))?;
    let temp = temp_sibling(dest).with_extension("jpg");

    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-v", "error", "-y"]);
    if kind == MediaKind::Video {
        let at = info.duration.map(|d| (d * 0.1).min(10.0)).unwrap_or(0.0);
        cmd.args(["-ss", &format!("{at:.3}")]);
    }
    cmd.arg("-i").arg(source).args([
        "-frames:v",
        "1",
        "-vf",
        &format!("scale='min({THUMBNAIL_WIDTH},iw)':-2:flags=bicubic"),
        "-q:v",
        "3",
        "-f",
        "image2",
    ]);
    cmd.arg(&temp);
    let res = ffmpeg::run(&mut cmd, cancel, Duration::from_secs(60));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    finish(&temp, dest)
}

// ---------------------------------------------------------------------------
// Tira de fotogramas (línea de tiempo)
// ---------------------------------------------------------------------------

/// Genera una tira horizontal de fotogramas repartidos por todo el vídeo, en una
/// sola imagen JPEG (cada fotograma mide `FILMSTRIP_TILE_HEIGHT` de alto). En
/// vídeos largos solo decodifica fotogramas clave, así que siempre es rápida.
/// Devuelve el número de fotogramas de la tira.
pub fn generate_filmstrip(
    tools: &FfmpegTools,
    source: &Path,
    info: &MediaInfo,
    dest: &Path,
    cancel: &CancelToken,
) -> Result<u32> {
    let duration = info.duration.filter(|d| *d > 0.0).ok_or_else(|| AstraError::InvalidInput("el vídeo no tiene duración".into()))?;
    std::fs::create_dir_all(dest.parent().expect("ruta con carpeta"))?;
    // Un fotograma cada ~2 s, entre 4 y el máximo.
    let tiles = ((duration / 2.0).ceil() as u32).clamp(4, FILMSTRIP_MAX_TILES);
    let fps = tiles as f64 / duration;
    let temp = temp_sibling(dest).with_extension("jpg");
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-v", "error", "-y"]);
    // En vídeos largos solo se decodifican fotogramas clave (mucho más rápido).
    if duration > 120.0 {
        cmd.args(["-skip_frame", "nokey"]);
    }
    // `tpad` repite el último fotograma para que la tira siempre se complete,
    // aunque haya pocos fotogramas clave o el vídeo termine antes de lo previsto.
    cmd.arg("-i")
        .arg(source)
        .args(["-map", "0:v:0", "-an", "-vf"])
        .arg(format!(
            "fps={fps:.6},tpad=stop_mode=clone:stop_duration={pad:.3},scale=-2:{h}:flags=bilinear,tile={tiles}x1:padding=0:margin=0",
            pad = duration + 1.0,
            h = FILMSTRIP_TILE_HEIGHT
        ))
        .args(["-frames:v", "1", "-q:v", "5", "-f", "image2"])
        .arg(&temp);
    if let Err(e) = ffmpeg::run(&mut cmd, cancel, Duration::from_secs(10 * 60)) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    finish(&temp, dest)?;
    Ok(tiles)
}

// ---------------------------------------------------------------------------
// Formas de onda
// ---------------------------------------------------------------------------

/// Forma de onda precalculada: `peaks` contiene pares (mínimo, máximo) en el rango −128…127.
#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub peaks_per_second: u32,
    pub peaks: Vec<(i8, i8)>,
}

impl Waveform {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 + self.peaks.len() * 2);
        out.extend_from_slice(WAVEFORM_MAGIC);
        out.extend_from_slice(&self.peaks_per_second.to_le_bytes());
        out.extend_from_slice(&(self.peaks.len() as u64).to_le_bytes());
        for (lo, hi) in &self.peaks {
            out.push(*lo as u8);
            out.push(*hi as u8);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let bad = || AstraError::InvalidInput("archivo de forma de onda dañado".into());
        if bytes.len() < 16 || &bytes[0..4] != WAVEFORM_MAGIC {
            return Err(bad());
        }
        let peaks_per_second = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let count = u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
        let body = &bytes[16..];
        if body.len() != count * 2 {
            return Err(bad());
        }
        Ok(Self {
            peaks_per_second,
            peaks: body.chunks_exact(2).map(|c| (c[0] as i8, c[1] as i8)).collect(),
        })
    }
}

/// Decodifica la primera pista de audio a mono 8 kHz y calcula los picos por bloques.
/// El audio se procesa en flujo continuo: la memoria no depende de la duración.
pub fn generate_waveform<P>(
    tools: &FfmpegTools,
    source: &Path,
    duration: Option<f64>,
    dest: &Path,
    cancel: &CancelToken,
    mut progress: P,
) -> Result<Waveform>
where
    P: FnMut(f64),
{
    std::fs::create_dir_all(dest.parent().expect("ruta con carpeta"))?;
    let samples_per_peak = (WAVEFORM_SAMPLE_RATE / WAVEFORM_PEAKS_PER_SECOND) as usize;
    let expected_samples = duration.map(|d| d * WAVEFORM_SAMPLE_RATE as f64);

    let mut peaks: Vec<(i8, i8)> = Vec::new();
    let mut carry: Option<u8> = None; // byte suelto entre bloques (muestras de 16 bits)
    let (mut lo, mut hi, mut n) = (i16::MAX, i16::MIN, 0usize);
    let mut total_samples = 0usize;

    let mut push_sample = |s: i16, peaks: &mut Vec<(i8, i8)>| {
        lo = lo.min(s);
        hi = hi.max(s);
        n += 1;
        if n == samples_per_peak {
            peaks.push(((lo >> 8) as i8, (hi >> 8) as i8));
            (lo, hi, n) = (i16::MAX, i16::MIN, 0);
        }
    };

    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-v", "error", "-i"])
        .arg(source)
        .args(["-map", "0:a:0", "-vn", "-ac", "1", "-ar"])
        .arg(WAVEFORM_SAMPLE_RATE.to_string())
        .args(["-f", "s16le", "-acodec", "pcm_s16le", "pipe:1"]);

    let mut last_report = 0.0;
    ffmpeg::run_streaming(&mut cmd, cancel, Duration::from_secs(60 * 60), |chunk| {
        // Una muestra de 16 bits puede quedar partida entre dos bloques.
        let mut bytes = chunk;
        if let (Some(low), Some((&high, rest))) = (carry, bytes.split_first()) {
            carry = None;
            push_sample(i16::from_le_bytes([low, high]), &mut peaks);
            total_samples += 1;
            bytes = rest;
        }
        let pairs = bytes.chunks_exact(2);
        if let [last] = pairs.remainder() {
            carry = Some(*last);
        }
        for pair in pairs {
            push_sample(i16::from_le_bytes([pair[0], pair[1]]), &mut peaks);
            total_samples += 1;
        }
        if let Some(expected) = expected_samples {
            let f = (total_samples as f64 / expected).min(1.0);
            if f - last_report > 0.02 {
                last_report = f;
                progress(f);
            }
        }
        Ok(())
    })?;
    if n > 0 {
        peaks.push(((lo >> 8) as i8, (hi >> 8) as i8));
    }

    let wf = Waveform {
        peaks_per_second: WAVEFORM_PEAKS_PER_SECOND,
        peaks,
    };
    let temp = temp_sibling(dest);
    std::fs::write(&temp, wf.to_bytes())?;
    finish(&temp, dest)?;
    Ok(wf)
}

// ---------------------------------------------------------------------------
// Proxies de previsualización
// ---------------------------------------------------------------------------

/// Medio de origen para generar un recurso derivado.
#[derive(Debug, Clone, Copy)]
pub struct AssetSource<'a> {
    pub path: &'a Path,
    pub kind: MediaKind,
    pub info: &'a MediaInfo,
    pub fingerprint: &'a Fingerprint,
}

impl<'a> AssetSource<'a> {
    pub fn of(item: &'a super::MediaItem) -> Self {
        Self {
            path: &item.path,
            kind: item.kind,
            info: &item.info,
            fingerprint: &item.fingerprint,
        }
    }
}

/// Genera un proxy ligero (H.264/AAC en MP4, o VP9/Opus en WebM si no hay H.264)
/// que la previsualización puede reproducir siempre. Devuelve la ruta creada.
pub fn generate_proxy<P>(
    tools: &FfmpegTools,
    encoder: Option<&ProxyEncoder>,
    src: AssetSource<'_>,
    proxy_dir: &Path,
    cancel: &CancelToken,
    mut progress: P,
) -> Result<PathBuf>
where
    P: FnMut(f64),
{
    std::fs::create_dir_all(proxy_dir)?;
    let key = src.fingerprint.cache_key();
    let info = src.info;
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-v", "error", "-y", "-nostdin", "-i"]).arg(src.path);

    let dest = match src.kind {
        MediaKind::Image => {
            cmd.args(["-frames:v", "1", "-f", "image2", "-c:v", "png"]);
            proxy_dir.join(format!("{key}.png"))
        }
        MediaKind::Audio => {
            cmd.args(["-map", "0:a:0", "-vn", "-c:a", "aac", "-b:a", "192k", "-ac", "2", "-movflags", "+faststart", "-f", "mp4"]);
            proxy_dir.join(format!("{key}.m4a"))
        }
        MediaKind::Video => {
            let enc = encoder.ok_or_else(|| {
                AstraError::Ffmpeg("esta instalación de FFmpeg no incluye ningún codificador H.264 ni VP9 utilizable".into())
            })?;
            let webm = enc.container == "webm";
            // Respeta la rotación (FFmpeg la aplica al decodificar) y limita la altura.
            cmd.args(["-map", "0:v:0", "-map", "0:a:0?", "-vf"])
                .arg(format!("scale=-2:'min({PROXY_MAX_HEIGHT},ih)':flags=bicubic,format=yuv420p"))
                .args(["-c:v", &enc.name]);
            cmd.args(encoder_quality_args(&enc.name));
            if webm {
                cmd.args(["-c:a", "libopus", "-b:a", "128k", "-ac", "2", "-f", "webm"]);
            } else {
                cmd.args(["-c:a", "aac", "-b:a", "160k", "-ac", "2", "-movflags", "+faststart", "-f", "mp4"]);
            }
            proxy_dir.join(format!("{key}.{}", if webm { "webm" } else { "mp4" }))
        }
    };
    cmd.args(["-progress", "pipe:1", "-nostats"]);
    let temp = temp_sibling(&dest);
    cmd.arg(&temp);

    let duration_us = info.duration.map(|d| d * 1_000_000.0);
    let mut pending = String::new();
    let res = ffmpeg::run_streaming(&mut cmd, cancel, Duration::from_secs(6 * 60 * 60), |chunk| {
        pending.push_str(&String::from_utf8_lossy(chunk));
        while let Some(pos) = pending.find('\n') {
            let line: String = pending.drain(..=pos).collect();
            if let (Some(total), Some(v)) = (duration_us, line.trim().strip_prefix("out_time_us=")) {
                if let Ok(us) = v.parse::<f64>() {
                    progress((us / total).clamp(0.0, 1.0));
                }
            }
        }
        Ok(())
    });
    if let Err(e) = res {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    finish(&temp, &dest)?;
    Ok(dest)
}

/// Parámetros de calidad razonables para cada codificador de proxies.
fn encoder_quality_args(name: &str) -> Vec<&'static str> {
    match name {
        "libx264" => vec!["-preset", "veryfast", "-crf", "23", "-tune", "fastdecode", "-g", "30"],
        "h264_nvenc" => vec!["-preset", "p4", "-cq", "23", "-g", "30"],
        "h264_qsv" => vec!["-global_quality", "23", "-g", "30"],
        "h264_amf" => vec!["-quality", "speed", "-rc", "cqp", "-qp_i", "23", "-qp_p", "23", "-g", "30"],
        "h264_mf" => vec!["-b:v", "6M", "-g", "30"],
        "libopenh264" => vec!["-b:v", "6M", "-g", "30"],
        "libvpx-vp9" => vec!["-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-b:v", "4M", "-g", "30"],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_roundtrip_and_corruption() {
        let wf = Waveform {
            peaks_per_second: 100,
            peaks: vec![(-128, 127), (0, 0), (-5, 9)],
        };
        let bytes = wf.to_bytes();
        assert_eq!(Waveform::from_bytes(&bytes).unwrap(), wf);
        assert!(Waveform::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(Waveform::from_bytes(b"nope").is_err());
    }
}
