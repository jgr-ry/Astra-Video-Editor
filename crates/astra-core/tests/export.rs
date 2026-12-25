//! Exportación real con FFmpeg: composición de capas, mezcla de audio con
//! ganancia, rangos, formatos, cancelación y validaciones.

mod common;

use astra_core::jobs::{JobId, JobState};
use astra_core::media::MediaKind;
use astra_core::project::ProjectSettings;
use astra_core::render::plan::FrameRange;
use astra_core::render::presets::{ExportFormat, Quality};
use astra_core::render::ExportSettings;
use astra_core::timeline::ops::{NewClip, PlaceMode, TimelineOp};
use astra_core::timeline::TrackKind;
use common::{copy_fixtures, tools, TestEnv};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use uuid::Uuid;

struct Montage {
    env: TestEnv,
    out: PathBuf,
}

/// Vídeo 720p de 3 s (con tono) + VP9 de 2 s detrás; una imagen encima entre
/// 1 s y 2 s; un WAV en la pista de audio con +6 dB durante los 2 primeros segundos.
fn montage() -> Montage {
    let env = TestEnv::new();
    env.editor.new_project("Montaje", ProjectSettings::default()).unwrap();
    let media = copy_fixtures(&["h264_720p30.mp4", "vp9_360p25.webm", "still.png", "tone_48k.wav"], &env.workdir("media"));
    env.editor.import(media, None).unwrap();
    env.wait();
    let snap = env.editor.snapshot().unwrap();
    let id = |name: &str| snap.project.media.iter().find(|m| m.name == name).unwrap().id;
    let clip = |media_id: Uuid, track_id: Option<Uuid>, start: i64, duration: Option<i64>| NewClip { media_id, track_id, start: Some(start), source_in_us: None, duration };
    let add = |items: Vec<NewClip>| env.editor.timeline_edit(TimelineOp::AddClips { items, mode: PlaceMode::Overwrite }).unwrap();

    add(vec![clip(id("h264_720p30.mp4"), None, 0, None), clip(id("vp9_360p25.webm"), None, 90, None)]);
    let r = env.editor.timeline_edit(TimelineOp::AddTrack { kind: TrackKind::Video, index: None }).unwrap();
    let top = r.snapshot.project.timeline.tracks.iter().filter(|t| t.kind == TrackKind::Video).nth(1).unwrap().id;
    add(vec![clip(id("still.png"), Some(top), 30, Some(30))]);
    let wav = add(vec![clip(id("tone_48k.wav"), None, 0, None)]);
    let wav_clip = wav.outcome.selection[0];
    env.editor
        .timeline_edit(TimelineOp::SetClipProps { clip_ids: vec![wav_clip], enabled: None, muted: None, volume: Some(2.0), audio_detached: None, audio_fade_in: None, audio_fade_out: None, eq: None, voice: None })
        .unwrap();
    assert_eq!(env.editor.snapshot().unwrap().project.timeline.duration(), 150);
    let out = env.workdir("salida");
    Montage { env, out }
}

fn settings(path: PathBuf, format: ExportFormat) -> ExportSettings {
    ExportSettings { path, format, width: 640, height: 360, quality: Quality::Balanced, encoder: None, hardware: false, range: None }
}

fn run_job(env: &TestEnv, job: JobId) -> JobState {
    assert!(env.editor.job_manager().wait_idle(Duration::from_secs(180)), "la exportación no terminó");
    let info = env.editor.job_manager().info(job).unwrap();
    if info.state != JobState::Succeeded {
        let finished: Vec<_> = env.sink.jobs.lock().iter().filter(|e| matches!(e, astra_core::events::JobEvent::Finished { .. })).cloned().collect();
        panic!("la exportación falló: {info:?}\n{finished:?}");
    }
    info.state
}

fn probe(path: &Path) -> serde_json::Value {
    let out = tools()
        .ffprobe_cmd()
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-count_frames"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Un fotograma decodificado como RGB de 640×360.
fn frame_at(path: &Path, seconds: f64) -> Vec<u8> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{seconds}"), "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    assert_eq!(out.stdout.len(), 640 * 360 * 3);
    out.stdout
}

fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * 640 + x) * 3;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn is_black(p: [u8; 3]) -> bool {
    p.iter().all(|&c| c < 24)
}

/// Pico (0–1) de un tramo de un WAV de 16 bits estéreo exportado.
fn peak(wav: &Path, from_s: f64, to_s: f64) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{from_s}"), "-t", &format!("{}", to_s - from_s), "-i"])
        .arg(wav)
        .args(["-f", "s16le", "-ac", "1", "-"])
        .output()
        .unwrap();
    out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs() as f64 / 32768.0).fold(0.0, f64::max)
}

#[test]
fn exports_mp4_with_layers_audio_and_exact_duration() {
    let m = montage();
    let started = m.env.editor.export(settings(m.out.join("Montaje final"), ExportFormat::Mp4H264)).unwrap();
    assert_eq!(started.path, m.out.join("Montaje final.mp4"), "se añade la extensión");
    run_job(&m.env, started.job_id);

    let info = probe(&started.path);
    let streams = info["streams"].as_array().unwrap();
    let v = streams.iter().find(|s| s["codec_type"] == "video").unwrap();
    let a = streams.iter().find(|s| s["codec_type"] == "audio").unwrap();
    assert_eq!(v["codec_name"], "h264");
    assert_eq!((v["width"].as_u64(), v["height"].as_u64()), (Some(640), Some(360)));
    assert_eq!(v["nb_read_frames"].as_str(), Some("150"), "5 s a 30 fps, ni uno más ni uno menos");
    assert_eq!(v["color_space"], "bt709");
    assert_eq!(a["codec_name"], "aac");
    assert_eq!(a["sample_rate"], "48000");
    let duration: f64 = info["format"]["duration"].as_str().unwrap().parse().unwrap();
    assert!((duration - 5.0).abs() < 0.1, "duración {duration}");

    // 0,5 s: el 720p llena el cuadro (sin bandas negras).
    let f = frame_at(&started.path, 0.5);
    assert!(!is_black(pixel(&f, 30, 180)));
    // 1,5 s: la imagen 4:3 está encima, encajada en 480×360 y centrada; a los
    // lados se ve el vídeo de la pista inferior.
    let f = frame_at(&started.path, 1.5);
    let still = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(common::fixtures().path("still.png"))
        .args(["-vf", "scale=480:360", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap()
        .stdout;
    let still_px = |x: usize, y: usize| {
        let i = (y * 480 + x) * 3;
        [still[i], still[i + 1], still[i + 2]]
    };
    for (x, y) in [(100, 60), (240, 180), (400, 300), (20, 340)] {
        let (a, b) = (pixel(&f, x + 80, y), still_px(x, y));
        let close = a.iter().zip(b.iter()).all(|(p, q)| (*p as i32 - *q as i32).abs() < 40);
        assert!(close, "en ({x},{y}) la exportación tiene {a:?} y la imagen {b:?}");
    }
    assert!(!is_black(pixel(&f, 30, 180)), "el vídeo de debajo asoma a los lados");
    // 4 s: el VP9 de 640×360 llena el cuadro (a 1 s de su inicio).
    let f = frame_at(&started.path, 4.0);
    let src = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "1.0", "-i"])
        .arg(common::fixtures().path("vp9_360p25.webm"))
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap()
        .stdout;
    for (x, y) in [(320, 180), (100, 100), (600, 300)] {
        let (a, b) = (pixel(&f, x, y), pixel(&src, x, y));
        assert!(a.iter().zip(b.iter()).all(|(p, q)| (*p as i32 - *q as i32).abs() < 40), "({x},{y}): {a:?} frente a {b:?}");
    }

    // No quedan temporales junto al archivo.
    let leftovers: Vec<_> = std::fs::read_dir(&m.out).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
}

#[test]
fn audio_only_export_mixes_with_clip_gain() {
    let m = montage();
    let started = m.env.editor.export(settings(m.out.join("mezcla.wav"), ExportFormat::Wav)).unwrap();
    run_job(&m.env, started.job_id);
    let info = probe(&started.path);
    let duration: f64 = info["format"]["duration"].as_str().unwrap().parse().unwrap();
    assert!((duration - 5.0).abs() < 0.02, "duración {duration}");
    // 0–2 s: el tono de 0,5 con +6 dB (≈1,0) más el del vídeo: llega al máximo.
    let head = peak(&started.path, 0.2, 1.8);
    assert!(head > 0.95, "pico {head}");
    // 3–5 s: solo el tono del VP9 (amplitud 1/8 por defecto en lavfi).
    let tail = peak(&started.path, 3.2, 4.8);
    assert!((0.08..0.2).contains(&tail), "pico {tail}");
}

#[test]
fn range_export_and_other_formats() {
    let m = montage();
    let mut s = settings(m.out.join("tramo.webm"), ExportFormat::WebmVp9);
    s.range = Some(FrameRange { start: 75, end: 105 }); // cruza el corte entre ambos vídeos
    s.quality = Quality::Small;
    let started = m.env.editor.export(s).unwrap();
    run_job(&m.env, started.job_id);
    let info = probe(&started.path);
    let v = info["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "video").unwrap().clone();
    assert_eq!(v["codec_name"], "vp9");
    assert_eq!(v["nb_read_frames"].as_str(), Some("30"));
    assert!(info["streams"].as_array().unwrap().iter().any(|s| s["codec_name"] == "opus"));

    let started = m.env.editor.export(settings(m.out.join("master.mov"), ExportFormat::MovProres)).unwrap();
    run_job(&m.env, started.job_id);
    let info = probe(&started.path);
    let v = info["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "video").unwrap().clone();
    assert_eq!(v["codec_name"], "prores");
    assert_eq!(v["pix_fmt"], "yuv422p10le");
}

#[test]
fn export_can_be_cancelled_and_leaves_nothing_behind() {
    let m = montage();
    let mut s = settings(m.out.join("cancelado.mp4"), ExportFormat::Mp4H264);
    s.width = 1920;
    s.height = 1080;
    let started = m.env.editor.export(s).unwrap();
    // Espera a que empiece a codificar fotogramas.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while m.env.editor.job_manager().info(started.job_id).unwrap().progress.unwrap_or(0.0) < 0.1 {
        assert!(std::time::Instant::now() < deadline, "no avanzó");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(m.env.editor.cancel_job(started.job_id));
    m.env.wait();
    assert_eq!(m.env.editor.job_manager().info(started.job_id).unwrap().state, JobState::Cancelled);
    let left: Vec<_> = std::fs::read_dir(&m.out).unwrap().collect();
    assert!(left.is_empty(), "quedaron archivos: {left:?}");
}

#[test]
fn export_validates_destination_and_content() {
    let m = montage();
    let snap = m.env.editor.snapshot().unwrap();
    let original = snap.project.media.iter().find(|x| x.kind == MediaKind::Video).unwrap().path.clone();
    let err = m.env.editor.export(settings(original.clone(), ExportFormat::Mp4H264)).unwrap_err().to_string();
    assert!(err.contains("nunca sobrescribe"), "{err}");
    let err = m.env.editor.export(settings(PathBuf::from("relativo.mp4"), ExportFormat::Mp4H264)).unwrap_err().to_string();
    assert!(err.contains("carpeta"), "{err}");
    let err = m.env.editor.export(settings(m.out.join("no/existe/x.mp4"), ExportFormat::Mp4H264)).unwrap_err().to_string();
    assert!(err.contains("no existe"), "{err}");

    let check = m.env.editor.export_check(&settings(m.out.join("x"), ExportFormat::Mp4H264)).unwrap();
    assert_eq!(check.frames, 150);
    assert!(check.error.is_none());
    assert!(check.estimated_bytes > 100_000);
    assert_eq!(check.encoder.as_deref(), Some("libx264"));

    // Un medio que desaparece impide exportar y se nombra.
    std::fs::rename(&original, original.with_extension("bak")).unwrap();
    let err = m.env.editor.export(settings(m.out.join("x.mp4"), ExportFormat::Mp4H264)).unwrap_err().to_string();
    assert!(err.contains("h264_720p30.mp4"), "{err}");

    // Línea de tiempo vacía.
    let env = TestEnv::new();
    env.editor.new_project("Vacío", ProjectSettings::default()).unwrap();
    let err = env.editor.export(settings(m.out.join("y.mp4"), ExportFormat::Mp4H264)).unwrap_err().to_string();
    assert!(err.contains("vacía"), "{err}");
}

#[test]
fn an_existing_file_is_announced_before_exporting() {
    let m = montage();
    let path = m.out.join("Montaje.wav");
    let check = |p: &Path| m.env.editor.export_check(&settings(p.to_path_buf(), ExportFormat::Wav)).unwrap();
    assert!(!check(&path).exists);
    std::fs::write(&path, b"la exportacion de ayer").unwrap();
    assert!(check(&path).exists);
}

/// Un reproductor que tiene abierto el archivo anterior impide sustituirlo en Windows.
#[cfg(windows)]
#[test]
fn a_finished_export_is_kept_when_the_old_file_is_in_use() {
    use std::os::windows::fs::OpenOptionsExt;
    let m = montage();
    let path = m.out.join("Montaje.wav");
    std::fs::write(&path, b"la exportacion de ayer").unwrap();
    let open = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    let r = m.env.editor.export(settings(path.clone(), ExportFormat::Wav)).unwrap();
    m.env.wait();
    assert_eq!(m.env.editor.job_manager().info(r.job_id).unwrap().state, JobState::Failed);
    drop(open);
    assert_eq!(std::fs::read(&path).unwrap(), b"la exportacion de ayer");
    let kept = m.out.join("Montaje (2).wav");
    assert!(std::fs::metadata(&kept).is_ok_and(|x| x.len() > 100_000), "{:?}", std::fs::read_dir(&m.out).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>());
}

#[test]
fn a_captured_frame_never_replaces_an_original() {
    let m = montage();
    let original = m.env.root.path().join("media").join("still.png");
    let before = std::fs::read(&original).unwrap();
    // En Windows es el mismo archivo aunque cambien las mayúsculas.
    let same = original.with_file_name(if cfg!(windows) { "STILL.png" } else { "still.png" });
    assert!(m.env.editor.capture_frame(0, &same).is_err());
    assert_eq!(std::fs::read(&original).unwrap(), before);
}
