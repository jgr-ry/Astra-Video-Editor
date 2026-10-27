//! Medios de prueba reales generados con FFmpeg (una vez por ejecución).

#![allow(dead_code)]

use astra_core::events::testing::RecordingSink;
use astra_core::ffmpeg::FfmpegTools;
use astra_core::{AppPaths, Editor};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub struct Fixtures {
    pub dir: PathBuf,
}

impl Fixtures {
    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

/// (archivo, argumentos de FFmpeg). Cubren contenedores, códecs, frecuencias,
/// rotación y frecuencia variable distintos.
const RECIPES: &[(&str, &[&str])] = &[
    ("h264_720p30.mp4", &[
        "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=3",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast", "-c:a", "aac", "-shortest",
    ]),
    ("vp9_360p25.webm", &[
        "-f", "lavfi", "-i", "testsrc=size=640x360:rate=25:duration=2",
        "-f", "lavfi", "-i", "sine=frequency=660:sample_rate=48000:duration=2",
        "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "500k", "-c:a", "libopus", "-shortest",
    ]),
    ("prores_ntsc.mov", &[
        "-f", "lavfi", "-i", "smptebars=size=640x360:rate=30000/1001:duration=2",
        "-f", "lavfi", "-i", "sine=frequency=1000:sample_rate=48000:duration=2",
        "-c:v", "prores_ks", "-profile:v", "0", "-c:a", "pcm_s16le", "-shortest",
    ]),
    ("vfr_phone.mp4", &[
        "-f", "lavfi", "-i", "testsrc=size=640x360:rate=30:duration=4",
        "-vf", "setpts='if(lt(N,60),N/30,2+(N-60)/12)/TB'", "-fps_mode", "vfr",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast",
    ]),
    // Seno de amplitud exacta 0,5 (la fuente `sine` usa 1/8 por defecto).
    ("tone_48k.wav", &[
        "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*440*t):s=48000:d=2",
        "-c:a", "pcm_s16le",
    ]),
    ("tone.mp3", &["-f", "lavfi", "-i", "sine=frequency=440:duration=2", "-c:a", "libmp3lame", "-b:a", "128k"]),
    ("tone.flac", &["-f", "lavfi", "-i", "sine=frequency=440:duration=2", "-c:a", "flac"]),
    ("still.png", &["-f", "lavfi", "-i", "testsrc=size=800x600:duration=1", "-frames:v", "1"]),
    // Colores planos para comprobar mezclas y ajustes de color con exactitud.
    ("red_2s.mp4", &["-f", "lavfi", "-i", "color=c=0xe02020:s=320x180:r=30:d=2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast"]),
    ("blue_2s.mp4", &["-f", "lavfi", "-i", "color=c=0x2040e0:s=320x180:r=30:d=2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast"]),
    // Voz con una pausa de 1,5 s (para quitar silencios).
    ("speech_gaps.wav", &["-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*440*t)*(lt(t\\,1)+gt(t\\,2.5)):s=48000:d=4", "-c:a", "pcm_s16le"]),
    // Dos planos de 1 s (para detectar cambios de plano).
    ("two_scenes.mp4", &[
        "-f", "lavfi", "-i", "color=c=0xe02020:s=320x180:r=30:d=1",
        "-f", "lavfi", "-i", "testsrc=s=320x180:r=30:d=1",
        "-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast",
    ]),
    // Tono grave de 60 Hz y amplitud 0,5 (ecualización).
    // Bombo a 120 pulsos por minuto (el primero a 0,25 s) sobre una nota continua.
    ("beat_120.wav", &["-f", "lavfi", "-i", "aevalsrc=0.8*sin(2*PI*55*t)*exp(-30*mod(t+0.25\\,0.5))+0.1*sin(2*PI*440*t):s=44100:d=8", "-c:a", "pcm_s16le"]),
    ("low_60hz.wav", &["-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*60*t):s=48000:d=2", "-c:a", "pcm_s16le"]),
    // Pantalla verde con un recuadro blanco en el centro (clave de color).
    ("greenscreen_2s.mp4", &[
        "-f", "lavfi", "-i", "color=c=0x00ff00:s=320x180:r=30:d=2",
        "-vf", "drawbox=x=120:y=60:w=80:h=60:color=white:t=fill", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast",
    ]),
    // Brillo que sube fotograma a fotograma y un tono solo en el último segundo (invertir).
    ("ramp_3s.mov", &[
        "-f", "lavfi", "-i", "color=c=black:s=320x180:r=30:d=3",
        "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*440*t)*gt(t\\,2):s=48000:d=3",
        "-vf", "geq=lum='N*2.5':cb=128:cr=128", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast",
        "-c:a", "pcm_s16le", "-shortest",
    ]),
    // Tono durante 1 s sobre un siseo constante de unos −35 dBFS (reducir ruido).
    ("noisy_tone.wav", &["-f", "lavfi", "-i", "aevalsrc=0.3*sin(2*PI*440*t)*lt(t\\,1)+0.03*(random(0)*2-1):s=48000:d=3", "-c:a", "pcm_s16le"]),
];

static FIXTURES: OnceLock<Fixtures> = OnceLock::new();

pub fn fixtures() -> &'static Fixtures {
    FIXTURES.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("astra-fixtures-v3");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, args) in RECIPES {
            let out = dir.join(name);
            if out.is_file() {
                continue;
            }
            let tmp = dir.join(format!("tmp-{name}"));
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-y"])
                .args(*args)
                .arg(&tmp)
                .status()
                .expect("ffmpeg debe estar instalado para las pruebas de integración");
            assert!(status.success(), "no se pudo generar {name}");
            std::fs::rename(&tmp, &out).unwrap();
        }
        // Vídeo con rotación de visualización (como los de un móvil en vertical).
        let rotated = dir.join("rotated.mp4");
        if !rotated.is_file() {
            let tmp = dir.join("tmp-rotated.mp4");
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-display_rotation", "90", "-i"])
                .arg(dir.join("h264_720p30.mp4"))
                .args(["-c", "copy"])
                .arg(&tmp)
                .status()
                .unwrap();
            assert!(status.success(), "no se pudo generar rotated.mp4");
            std::fs::rename(&tmp, &rotated).unwrap();
        }
        // Archivos dañados: basura, vacío y truncado (sin índice moov).
        std::fs::write(dir.join("garbage.mp4"), (0..50_000u32).map(|i| (i * 7 % 256) as u8).collect::<Vec<_>>()).unwrap();
        std::fs::write(dir.join("empty.mov"), b"").unwrap();
        let full = std::fs::read(dir.join("h264_720p30.mp4")).unwrap();
        std::fs::write(dir.join("truncated.mp4"), &full[..full.len() / 3]).unwrap();
        Fixtures { dir }
    })
}

pub const VALID_MEDIA: &[&str] = &[
    "h264_720p30.mp4", "vp9_360p25.webm", "prores_ntsc.mov", "vfr_phone.mp4", "rotated.mp4",
    "tone_48k.wav", "tone.mp3", "tone.flac", "still.png",
];
pub const BROKEN_MEDIA: &[&str] = &["garbage.mp4", "empty.mov", "truncated.mp4"];

pub fn tools() -> FfmpegTools {
    FfmpegTools::locate(&[]).expect("FFmpeg en el PATH")
}

/// Entorno aislado: carpetas de la aplicación en un directorio temporal.
pub struct TestEnv {
    pub root: tempfile::TempDir,
    pub sink: Arc<RecordingSink>,
    pub editor: Editor,
}

impl TestEnv {
    pub fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let editor = Editor::new(paths_in(root.path()), sink.clone());
        Self { root, sink, editor }
    }

    /// Simula reiniciar la aplicación con las mismas carpetas (p. ej. tras un fallo).
    pub fn restart(&self) -> Editor {
        Editor::new(paths_in(self.root.path()), self.sink.clone())
    }

    pub fn wait(&self) {
        assert!(self.editor.job_manager().wait_idle(Duration::from_secs(120)), "los trabajos no terminaron a tiempo");
    }

    pub fn workdir(&self, name: &str) -> PathBuf {
        let p = self.root.path().join(name);
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}

pub fn paths_in(root: &Path) -> AppPaths {
    AppPaths {
        config_dir: root.join("config"),
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        ffmpeg_search_dirs: vec![],
    }
}

/// Copia medios de prueba a una carpeta propia del test (para poder moverlos o borrarlos).
pub fn copy_fixtures(names: &[&str], dest: &Path) -> Vec<PathBuf> {
    std::fs::create_dir_all(dest).unwrap();
    names
        .iter()
        .map(|n| {
            let to = dest.join(n);
            std::fs::copy(fixtures().path(n), &to).unwrap();
            to
        })
        .collect()
}
