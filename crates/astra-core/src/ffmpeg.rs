//! Localización y ejecución de FFmpeg / FFprobe.
//!
//! Astra usa los ejecutables de FFmpeg como procesos externos en lugar de
//! enlazar sus librerías. Esto aísla los fallos de decodificación (un archivo
//! dañado no puede tumbar la aplicación), permite cancelar cualquier operación
//! matando el proceso y mantiene limpia la separación de licencias (LGPL).

use crate::cancel::CancelToken;
use crate::{AstraError, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
const EXE_SUFFIX: &str = ".exe";
#[cfg(not(windows))]
const EXE_SUFFIX: &str = "";

/// Rutas a los ejecutables de FFmpeg que usará la aplicación.
#[derive(Debug, Clone)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Primera línea de `ffmpeg -version`.
    pub version: String,
}

impl FfmpegTools {
    /// Busca FFmpeg en este orden:
    /// 1. La variable de entorno `ASTRA_FFMPEG_DIR`.
    /// 2. Las carpetas indicadas (recursos incluidos en la aplicación, junto al ejecutable…).
    /// 3. El `PATH` del sistema.
    pub fn locate(search_dirs: &[PathBuf]) -> Result<Self> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(env_dir) = std::env::var_os("ASTRA_FFMPEG_DIR") {
            dirs.push(PathBuf::from(env_dir));
        }
        dirs.extend(search_dirs.iter().cloned());
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }

        for dir in dirs {
            let ffmpeg = dir.join(format!("ffmpeg{EXE_SUFFIX}"));
            let ffprobe = dir.join(format!("ffprobe{EXE_SUFFIX}"));
            if ffmpeg.is_file() && ffprobe.is_file() {
                match Self::from_paths(ffmpeg, ffprobe) {
                    Ok(tools) => return Ok(tools),
                    Err(e) => log::warn!("FFmpeg en {} no es utilizable: {e}", dir.display()),
                }
            }
        }
        Err(AstraError::FfmpegMissing)
    }

    pub fn from_paths(ffmpeg: PathBuf, ffprobe: PathBuf) -> Result<Self> {
        let mut tools = Self {
            ffmpeg,
            ffprobe,
            version: String::new(),
        };
        let out = run(tools.ffmpeg_cmd().arg("-version"), &CancelToken::new(), Duration::from_secs(15))?;
        tools.version = String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("ffmpeg")
            .to_string();
        Ok(tools)
    }

    pub fn ffmpeg_cmd(&self) -> Command {
        base_command(&self.ffmpeg)
    }

    pub fn ffprobe_cmd(&self) -> Command {
        base_command(&self.ffprobe)
    }

    /// Lista los nombres de los codificadores compilados en esta build de FFmpeg.
    pub fn list_encoders(&self) -> Result<Vec<String>> {
        let out = run(
            self.ffmpeg_cmd().args(["-hide_banner", "-encoders"]),
            &CancelToken::new(),
            Duration::from_secs(15),
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        // Formato: " V....D libx264   descripción"
        Ok(text
            .lines()
            .filter_map(|l| {
                let mut parts = l.split_whitespace();
                let flags = parts.next()?;
                let name = parts.next()?;
                (flags.len() == 6 && flags.chars().all(|c| c.is_ascii_uppercase() || c == '.'))
                    .then(|| name.to_string())
            })
            .collect())
    }
}

fn base_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        // Evita que aparezca una ventana de consola por cada proceso de FFmpeg.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Resultado de un proceso terminado.
pub struct ProcessOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Ejecuta un proceso y recoge su salida, con cancelación y límite de tiempo.
/// Si el proceso termina con error, devuelve `AstraError::Ffmpeg` con el final de stderr.
pub fn run(cmd: &mut Command, cancel: &CancelToken, timeout: Duration) -> Result<ProcessOutput> {
    run_inner(cmd, cancel, timeout, true, |_| Ok(()))
}

/// Como [`run`], pero entrega stdout por bloques a `on_stdout` mientras el proceso
/// sigue en marcha (para formas de onda y progreso). En este modo stdout no se acumula
/// y `ProcessOutput::stdout` vuelve vacío.
pub fn run_streaming<F>(cmd: &mut Command, cancel: &CancelToken, timeout: Duration, on_stdout: F) -> Result<ProcessOutput>
where
    F: FnMut(&[u8]) -> Result<()>,
{
    run_inner(cmd, cancel, timeout, false, on_stdout)
}

fn run_inner<F>(
    cmd: &mut Command,
    cancel: &CancelToken,
    timeout: Duration,
    collect_stdout: bool,
    mut on_stdout: F,
) -> Result<ProcessOutput>
where
    F: FnMut(&[u8]) -> Result<()>,
{
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AstraError::FfmpegMissing
        } else {
            AstraError::Io(e)
        }
    })?;

    // stderr se lee en otro hilo para que el proceso no se bloquee si lo llena.
    let mut stderr_pipe = child.stderr.take().expect("stderr capturado");
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    // stdout también se lee en un hilo; los bloques llegan por un canal para
    // poder vigilar cancelación y tiempo límite desde aquí.
    let mut stdout_pipe = child.stdout.take().expect("stdout capturado");
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
    let stdout_thread = thread::spawn(move || {
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            match stdout_pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(chunk[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let started = Instant::now();
    let mut stdout = Vec::new();
    let mut callback_error: Option<AstraError> = None;

    loop {
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(bytes) => {
                if callback_error.is_none() {
                    if let Err(e) = on_stdout(&bytes) {
                        callback_error = Some(e);
                        kill(&mut child);
                    }
                }
                if collect_stdout {
                    stdout.extend_from_slice(&bytes);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let stop = if cancel.is_cancelled() {
            Some(AstraError::Cancelled)
        } else if started.elapsed() > timeout {
            Some(AstraError::Timeout(cmd.get_program().to_string_lossy().into_owned()))
        } else {
            None
        };
        if let Some(err) = stop {
            kill(&mut child);
            // Soltar el receptor desbloquea al hilo lector si el canal estaba lleno.
            drop(rx);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(err);
        }
    }

    let status = child.wait()?;
    let _ = stdout_thread.join();
    let stderr = stderr_thread.join().unwrap_or_default();

    if let Some(e) = callback_error {
        return Err(e);
    }
    if cancel.is_cancelled() {
        return Err(AstraError::Cancelled);
    }
    if !status.success() {
        return Err(AstraError::Ffmpeg(stderr_tail(&stderr)));
    }
    Ok(ProcessOutput { stdout, stderr })
}

fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Últimas líneas útiles de stderr, para mensajes de error comprensibles.
pub fn stderr_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(4);
    let tail = lines[start..].join(" | ");
    if tail.is_empty() {
        "el proceso terminó con un error sin descripción".to_string()
    } else {
        tail
    }
}

// ---------------------------------------------------------------------------
// Codificadores disponibles
// ---------------------------------------------------------------------------

/// Codificador H.264 (o alternativa) elegido para generar proxies de previsualización.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyEncoder {
    /// Nombre del codificador en FFmpeg (`h264_nvenc`, `libx264`, `libvpx-vp9`…).
    pub name: String,
    /// `true` si usa la GPU o un bloque de hardware dedicado.
    pub hardware: bool,
    /// Contenedor de salida: `mp4` para H.264, `webm` para VP9.
    pub container: String,
}

/// Capacidades de codificación detectadas en este equipo.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderCatalog {
    /// Codificadores de vídeo compilados en FFmpeg que nos interesan.
    pub available: Vec<String>,
    /// Codificadores por hardware que han superado una codificación de prueba real.
    pub working_hardware: Vec<String>,
    /// Codificador elegido para los proxies, si hay alguno utilizable.
    pub proxy: Option<ProxyEncoder>,
}

/// Orden de preferencia para proxies: hardware primero, después software.
const PROXY_CANDIDATES: &[(&str, bool, &str)] = &[
    ("h264_nvenc", true, "mp4"),
    ("h264_qsv", true, "mp4"),
    ("h264_amf", true, "mp4"),
    ("h264_mf", true, "mp4"),
    ("libx264", false, "mp4"),
    ("libopenh264", false, "mp4"),
    ("libvpx-vp9", false, "webm"),
];

const HARDWARE_ENCODERS: &[&str] = &[
    "h264_nvenc", "hevc_nvenc", "av1_nvenc",
    "h264_qsv", "hevc_qsv", "av1_qsv",
    "h264_amf", "hevc_amf", "av1_amf",
    "h264_mf", "hevc_mf",
];

impl EncoderCatalog {
    /// Detecta qué codificadores existen y cuáles funcionan de verdad en este equipo.
    /// Los codificadores por hardware aparecen en la lista aunque no haya GPU compatible,
    /// así que cada candidato se prueba con una codificación diminuta.
    pub fn detect(tools: &FfmpegTools) -> Self {
        let listed = match tools.list_encoders() {
            Ok(l) => l,
            Err(e) => {
                log::warn!("No se pudo listar los codificadores de FFmpeg: {e}");
                return Self::default();
            }
        };
        let interesting: Vec<String> = listed
            .iter()
            .filter(|n| {
                HARDWARE_ENCODERS.contains(&n.as_str())
                    || PROXY_CANDIDATES.iter().any(|(c, _, _)| c == n)
                    || matches!(n.as_str(), "libx265" | "libsvtav1" | "libaom-av1" | "prores_ks" | "aac" | "libopus" | "libmp3lame" | "flac")
            })
            .cloned()
            .collect();

        let mut working_hardware = Vec::new();
        for hw in HARDWARE_ENCODERS {
            if listed.iter().any(|n| n == hw) && test_encode(tools, hw) {
                working_hardware.push(hw.to_string());
            }
        }

        let proxy = PROXY_CANDIDATES
            .iter()
            .filter(|(name, _, _)| listed.iter().any(|n| n == name))
            .find(|(name, hardware, _)| {
                if *hardware {
                    working_hardware.iter().any(|w| w == name)
                } else {
                    test_encode(tools, name)
                }
            })
            .map(|(name, hardware, container)| ProxyEncoder {
                name: name.to_string(),
                hardware: *hardware,
                container: container.to_string(),
            });

        log::info!("Codificador de proxies: {:?}; hardware operativo: {:?}", proxy, working_hardware);
        Self {
            available: interesting,
            working_hardware,
            proxy,
        }
    }
}

/// Codifica 5 fotogramas de prueba en memoria para comprobar que el codificador funciona.
fn test_encode(tools: &FfmpegTools, encoder: &str) -> bool {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args([
        "-v", "error", "-f", "lavfi", "-i", "color=c=gray:s=256x144:r=25:d=0.2",
        "-frames:v", "5", "-pix_fmt", "yuv420p", "-c:v", encoder, "-f", "null", "-",
    ]);
    let ok = run(&mut cmd, &CancelToken::new(), Duration::from_secs(20)).is_ok();
    log::debug!("Prueba del codificador {encoder}: {}", if ok { "correcta" } else { "no disponible" });
    ok
}
