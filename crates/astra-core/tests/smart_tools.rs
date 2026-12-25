//! Herramientas automáticas y avanzadas con medios reales: normalizar volumen,
//! quitar silencios, dividir por planos, subtítulos, congelar fotograma,
//! capturar un fotograma, invertir y reducir ruido.

mod common;

use astra_core::jobs::{JobId, JobState};
use astra_core::media::process::{ClipProcess, DenoiseStrength};
use astra_core::project::ProjectSettings;
use astra_core::render::presets::{ExportFormat, Quality};
use astra_core::render::ExportSettings;
use astra_core::timeline::ops::{NewClip, PlaceMode, TimelineOp};
use astra_core::timeline::TrackKind;
use common::{copy_fixtures, TestEnv};
use std::process::Command;
use std::time::Duration;
use uuid::Uuid;

fn setup(names: &[&str]) -> (TestEnv, Vec<Uuid>) {
    let env = TestEnv::new();
    let settings = ProjectSettings { width: 320, height: 180, ..ProjectSettings::default() };
    env.editor.new_project("Herramientas", settings).unwrap();
    let media = copy_fixtures(names, &env.workdir("media"));
    env.editor.import(media, None).unwrap();
    env.wait();
    let snap = env.editor.snapshot().unwrap();
    let ids = names.iter().map(|n| snap.project.media.iter().find(|m| m.name == *n).unwrap().id).collect();
    (env, ids)
}

fn add(env: &TestEnv, media_id: Uuid, start: i64) -> Uuid {
    env.editor
        .timeline_edit(TimelineOp::AddClips { items: vec![NewClip { media_id, track_id: None, start: Some(start), source_in_us: None, duration: None }], mode: PlaceMode::Overwrite })
        .unwrap()
        .outcome
        .selection[0]
}

fn finish(env: &TestEnv, job: JobId) {
    assert!(env.editor.job_manager().wait_idle(Duration::from_secs(120)));
    let info = env.editor.job_manager().info(job).unwrap();
    assert_eq!(info.state, JobState::Succeeded, "{info:?}");
}

#[test]
fn normalize_sets_volume_from_measured_loudness() {
    let (env, ids) = setup(&["tone_48k.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.normalize_audio(vec![clip], -23.0).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    let c = snap.project.timeline.find_clip(clip).unwrap().1;
    // Un seno de amplitud 0,5 suena mucho más fuerte que −23 LUFS: hay que bajarlo.
    assert!(c.volume < 0.5 && c.volume > 0.02, "volumen {}", c.volume);
    assert_eq!(snap.undo_label.as_deref(), Some("Normalizar volumen"));
}

#[test]
fn remove_silences_cuts_the_pause_and_closes_the_gap() {
    let (env, ids) = setup(&["speech_gaps.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.remove_silences(clip, -35.0, 0.5).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    let audio = snap.project.timeline.tracks.iter().find(|t| t.kind == TrackKind::Audio).unwrap();
    assert_eq!(audio.clips.len(), 2, "{:?}", audio.clips.iter().map(|c| (c.start, c.duration)).collect::<Vec<_>>());
    // 4 s menos la pausa de 1,5 s (con 0,1 s de margen a cada lado) = 2,7 s = 81 fotogramas.
    let total = snap.project.timeline.duration();
    assert!((80..=82).contains(&total), "duración {total}");
    assert_eq!(audio.clips[0].end(), audio.clips[1].start, "sin hueco");
    // Se deshace en un paso.
    let undone = env.editor.undo().unwrap();
    assert_eq!(undone.project.timeline.duration(), 120);
}

#[test]
fn split_scenes_cuts_at_the_scene_change() {
    let (env, ids) = setup(&["two_scenes.mp4"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.split_scenes(clip, 0.3).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    let v = &snap.project.timeline.tracks.iter().find(|t| t.kind == TrackKind::Video).unwrap().clips;
    assert_eq!(v.len(), 2);
    assert!((29..=31).contains(&v[1].start), "corte en {}", v[1].start);
}

#[test]
fn subtitles_round_trip_through_srt() {
    let (env, _) = setup(&["tone_48k.wav"]);
    let dir = env.workdir("subs");
    let srt = dir.join("entrada.srt");
    std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:02,000\nHola\n\n2\n00:00:02,500 --> 00:00:04,000\nAdiós\ny hasta luego\n").unwrap();
    let r = env.editor.import_subtitles(&srt).unwrap();
    assert_eq!(r.outcome.selection.len(), 2);
    let track = r.snapshot.project.timeline.tracks.iter().find(|t| t.name.starts_with("Subtítulos")).unwrap();
    assert_eq!(track.clips[0].start, 15);
    assert_eq!(track.clips[1].text().unwrap().content, "Adiós\ny hasta luego");
    let out = env.editor.export_subtitles(None, &dir.join("salida")).unwrap();
    assert_eq!(out.count, 2);
    let text = std::fs::read_to_string(&out.path).unwrap();
    assert!(text.contains("00:00:00,500 --> 00:00:02,000\r\nHola"), "{text}");
    assert!(text.contains("Adiós\r\ny hasta luego"));
}

#[test]
fn freeze_frame_exports_identical_frames_and_capture_writes_png() {
    let (env, ids) = setup(&["two_scenes.mp4"]);
    let clip = add(&env, ids[0], 0);
    // Congela el fotograma 45 (segundo plano, testsrc en movimiento) durante 1 s.
    env.editor.timeline_edit(TimelineOp::FreezeFrame { clip_id: clip, frame: 45, duration: 30 }).unwrap();
    assert_eq!(env.editor.snapshot().unwrap().project.timeline.duration(), 90);
    let out = env.workdir("out").join("congelado.mp4");
    let s = ExportSettings { path: out.clone(), format: ExportFormat::Mp4H264, width: 320, height: 180, quality: Quality::High, encoder: None, hardware: false, range: None };
    let started = env.editor.export(s).unwrap();
    finish(&env, started.job_id);
    let frame = |n: usize| {
        Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&out)
            .args(["-vf", &format!("select=eq(n\\,{n})"), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .output()
            .unwrap()
            .stdout
    };
    let (a, b) = (frame(50), frame(70));
    let diff: u64 = a.iter().zip(&b).map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs() as u64).sum();
    assert!(diff / (a.len() as u64) < 2, "los fotogramas congelados deben ser iguales (diferencia media {})", diff / a.len() as u64);
    // Captura del fotograma 10 (plano rojo) como PNG a la resolución del proyecto.
    let png = env.editor.capture_frame(10, &env.workdir("caps").join("captura")).unwrap();
    assert!(png.extension().is_some_and(|e| e == "png"));
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=width,height", "-of", "csv=p=0"])
        .arg(&png)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "320,180");
}

#[test]
fn ducking_lowers_the_music_while_someone_speaks() {
    // La «voz» suena de 0 a 1 s y de 2,5 a 4 s; la música, 2 s seguidos de tono.
    let (env, ids) = setup(&["speech_gaps.wav", "tone_48k.wav"]);
    let music = add(&env, ids[1], 0);
    // La música en su propia pista de audio; la voz, en la primera.
    env.editor.timeline_edit(TimelineOp::MoveClips { clip_ids: vec![music], delta: 0, track_shift: 1, shift_kind: TrackKind::Audio }).unwrap();
    add(&env, ids[0], 0);
    let job = env.editor.duck_under_voice(music, -12.0).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    let c = snap.project.timeline.find_clip(music).unwrap().1;
    let keys = &c.look.keyframes.volume;
    assert!(!keys.is_empty(), "hay fotogramas clave de volumen");
    let at = |f: f64| astra_core::timeline::style::eval_keys(keys, f).unwrap();
    let ducked = 10f64.powf(-12.0 / 20.0);
    assert!((at(15.0) - ducked).abs() < 0.02, "con voz: {}", at(15.0));
    assert!((at(52.0) - 1.0).abs() < 0.02, "sin voz: {}", at(52.0));
    assert_eq!(snap.undo_label.as_deref(), Some("Bajar con la voz"));
    // Sin voces que se solapen, se explica por qué no se puede.
    let (env2, ids2) = setup(&["tone_48k.wav"]);
    let alone = add(&env2, ids2[0], 0);
    assert!(env2.editor.duck_under_voice(alone, -12.0).is_err());
}

/// Brillo medio (0–255, en RGB) de un fotograma de un archivo.
fn luma(path: &std::path::Path, n: usize) -> f64 {
    let px = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vf", &format!("select=eq(n\\,{n})"), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap()
        .stdout;
    assert!(!px.is_empty(), "no hay fotograma {n}");
    px.iter().map(|v| *v as f64).sum::<f64>() / px.len() as f64
}

/// Nivel RMS (dBFS) de un tramo del sonido de un archivo.
fn rms_db(path: &std::path::Path, from: f64, to: f64) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-v", "info", "-i"])
        .arg(path)
        .args(["-vn", "-af", &format!("atrim={from}:{to},astats=measure_perchannel=none"), "-f", "null", "-"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let line = text.lines().find(|l| l.contains("RMS level dB")).expect("astats");
    let v = line.rsplit(':').next().unwrap().trim();
    if v == "-inf" {
        -150.0
    } else {
        v.parse().unwrap()
    }
}

fn export_all(env: &TestEnv, name: &str) -> std::path::PathBuf {
    let out = env.workdir("out").join(name);
    let s = ExportSettings { path: out.clone(), format: ExportFormat::Mp4H264, width: 320, height: 180, quality: Quality::High, encoder: None, hardware: false, range: None };
    let started = env.editor.export(s).unwrap();
    finish(env, started.job_id);
    started.path
}

#[test]
fn reverse_plays_the_clip_backwards_without_touching_the_original() {
    let (env, ids) = setup(&["ramp_3s.mov"]);
    let original = env.editor.snapshot().unwrap().project.media[0].clone();
    let before = std::fs::read(&original.path).unwrap();
    // Del segundo 0,5 al 2,5 (con medio segundo de margen a cada lado).
    let clip = env
        .editor
        .timeline_edit(TimelineOp::AddClips { items: vec![NewClip { media_id: ids[0], track_id: None, start: Some(0), source_in_us: Some(500_000), duration: Some(60) }], mode: PlaceMode::Overwrite })
        .unwrap()
        .outcome
        .selection[0];
    let job = env.editor.process_clip(clip, ClipProcess::Reverse).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.undo_label.as_deref(), Some("Invertir clip"));
    let c = snap.project.timeline.find_clip(clip).unwrap().1.clone();
    let m = snap.project.media.iter().find(|m| Some(m.id) == c.media_id()).unwrap();
    assert_ne!(m.id, ids[0], "el clip usa el archivo invertido");
    assert!(m.path.file_name().unwrap().to_string_lossy().contains("(invertido)"));
    assert!(m.path.starts_with(env.root.path().join("data")), "sin guardar, va a los datos de la aplicación: {:?}", m.path);
    // 3 s de origen = 2 s del clip + 0,5 s de margen a cada lado.
    assert!((m.info.duration.unwrap() - 3.0).abs() < 0.05, "{:?}", m.info.duration);
    assert!((c.source_in_us - 500_000).abs() < 40_000, "{}", c.source_in_us);
    assert_eq!((c.start, c.duration), (0, 60), "no se mueve nada en la línea de tiempo");
    // El original sigue igual.
    assert_eq!(std::fs::read(&original.path).unwrap(), before);

    // Exportado: empieza claro (fotograma 74 del original) y acaba oscuro (fotograma 15).
    let out = export_all(&env, "invertido.mp4");
    let (first, last) = (luma(&out, 0), luma(&out, 59));
    let (want_first, want_last) = (luma(&original.path, 74), luma(&original.path, 15));
    assert!((first - want_first).abs() < 3.5, "primer fotograma {first} (original {want_first})");
    assert!((last - want_last).abs() < 3.5, "último fotograma {last} (original {want_last})");
    for n in [10usize, 30, 50] {
        assert!(luma(&out, n) > luma(&out, n + 5), "baja de brillo en el fotograma {n}");
    }
    // El tono (2–2,5 s del original) suena ahora al principio.
    assert!(rms_db(&out, 0.05, 0.45) > -12.0, "tono al principio");
    assert!(rms_db(&out, 0.6, 1.9) < -50.0, "silencio después");

    // Deshacer devuelve el clip a su medio original.
    env.editor.undo().unwrap();
    let snap = env.editor.snapshot().unwrap();
    let c = snap.project.timeline.find_clip(clip).unwrap().1;
    assert_eq!((c.media_id(), c.source_in_us), (Some(ids[0]), 500_000));
    assert_eq!(snap.project.media.len(), 1);
}

#[test]
fn denoise_cleans_the_hiss_and_keeps_the_tone() {
    let (env, ids) = setup(&["noisy_tone.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.process_clip(clip, ClipProcess::Denoise { strength: DenoiseStrength::Medium }).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.undo_label.as_deref(), Some("Reducir ruido"));
    let c = snap.project.timeline.find_clip(clip).unwrap().1;
    let src = &snap.project.media.iter().find(|m| m.id == ids[0]).unwrap().path;
    let clean = &snap.project.media.iter().find(|m| Some(m.id) == c.media_id()).unwrap().path;
    assert!(clean.to_string_lossy().ends_with("(sin ruido).wav"), "{clean:?}");
    let (hiss_before, hiss_after) = (rms_db(src, 1.5, 2.9), rms_db(clean, 1.5, 2.9));
    assert!(hiss_after < hiss_before - 12.0, "siseo {hiss_before:.1} → {hiss_after:.1} dB");
    let (tone_before, tone_after) = (rms_db(src, 0.1, 0.9), rms_db(clean, 0.1, 0.9));
    assert!((tone_after - tone_before).abs() < 1.0, "tono {tone_before:.1} → {tone_after:.1} dB");
}

#[test]
fn denoise_on_a_video_separates_its_sound_first() {
    // Opus empieza unos milisegundos antes de cero: la copia limpia debe durar lo mismo.
    let (env, ids) = setup(&["vp9_360p25.webm"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.process_clip(clip, ClipProcess::Denoise { strength: DenoiseStrength::Light }).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    let tl = &snap.project.timeline;
    let (vt, v) = tl.find_clip(clip).unwrap();
    assert_eq!(vt.kind, TrackKind::Video);
    assert!(v.audio_detached, "el vídeo ya no suena por sí mismo");
    assert_eq!(v.media_id(), Some(ids[0]), "la imagen sigue siendo la original");
    let linked = tl.linked_ids(clip);
    let audio = linked.iter().filter_map(|id| tl.find_clip(*id)).find(|(t, _)| t.kind == TrackKind::Audio).expect("clip de sonido").1;
    assert_ne!(audio.media_id(), Some(ids[0]));
    assert_eq!((audio.start, audio.duration), (v.start, v.duration));
    // Un solo paso de deshacer lo devuelve todo.
    env.editor.undo().unwrap();
    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.project.timeline.clips().count(), 1);
    assert!(!snap.project.timeline.find_clip(clip).unwrap().1.audio_detached);
    // Imágenes y textos no se procesan.
    let (env2, ids2) = setup(&["still.png"]);
    let still = add(&env2, ids2[0], 0);
    assert!(env2.editor.process_clip(still, ClipProcess::Reverse).is_err());
}

#[test]
fn reverse_joins_its_chunks_without_losing_or_repeating_frames() {
    let env = TestEnv::new();
    let src = copy_fixtures(&["ramp_3s.mov"], &env.workdir("media")).remove(0);
    let dest = env.workdir("out").join("al-reves.mov");
    // Como si fuera 8K: trozos de 8 fotogramas (12 trozos para 90).
    let span = astra_core::media::process::Span { path: &src, start_us: 0, dur_us: 3_000_000, has_video: true, has_audio: true, fps: 30.0, variable_frame_rate: false, size: (7680, 4320), audio_chunk_us: 700_000 };
    astra_core::media::process::reverse(&common::tools(), &span, &dest, &astra_core::cancel::CancelToken::new(), |_| {}).unwrap();
    let count = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(&dest)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&count.stdout).trim(), "90");
    // Igual que invertirlo de una sola vez (fotograma a fotograma, también en las uniones).
    let reference = env.workdir("ref").join("referencia.mov");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&src)
        .args(["-map", "0:v:0", "-vf", "reverse", "-c:v", "prores_ks", "-profile:v", "2", "-pix_fmt", "yuv422p10le"])
        .arg(&reference)
        .status()
        .unwrap();
    assert!(ok.success());
    let means = |p: &std::path::Path| -> Vec<f64> {
        let px = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(p)
            .args(["-vf", "scale=8:8:flags=area", "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .output()
            .unwrap()
            .stdout;
        px.chunks(64).map(|c| c.iter().map(|v| *v as f64).sum::<f64>() / 64.0).collect()
    };
    let (got, want) = (means(&dest), means(&reference));
    assert_eq!(got.len(), want.len());
    for (n, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!((g - w).abs() < 1.0, "fotograma {n}: {g} (de una vez: {w})");
    }
    // El sonido, invertido en trozos de 0,7 s: dura exactamente lo mismo y el tono
    // (último segundo del original) queda en el primero, sin huecos en las uniones.
    let audio_s: f64 = String::from_utf8_lossy(
        &Command::new("ffprobe").args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(&dest).output().unwrap().stdout,
    )
    .trim()
    .parse()
    .unwrap();
    assert!((audio_s - 3.0).abs() < 0.002, "sonido de {audio_s} s");
    for (from, to) in [(0.05, 0.65), (0.65, 0.75), (0.75, 0.95)] {
        assert!(rms_db(&dest, from, to) > -10.0, "tono entre {from} y {to}");
    }
    assert!(rms_db(&dest, 1.05, 2.95) < -50.0);
    // No quedan archivos de trabajo.
    let left: Vec<_> = std::fs::read_dir(dest.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, vec![std::ffi::OsString::from("al-reves.mov")]);
}


fn media_of(env: &TestEnv, clip: Uuid) -> astra_core::media::MediaItem {
    let snap = env.editor.snapshot().unwrap();
    let c = snap.project.timeline.find_clip(clip).unwrap().1.clone();
    snap.project.media.iter().find(|m| Some(m.id) == c.media_id()).unwrap().clone()
}

#[test]
fn reverse_of_a_variable_frame_rate_video_keeps_its_length() {
    // 2 s a 30 fps y después 5 s a 12 fps: la imagen invertida debe durar lo mismo que el original.
    let (env, ids) = setup(&["vfr_phone.mp4"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.process_clip(clip, ClipProcess::Reverse).unwrap();
    finish(&env, job);
    let m = media_of(&env, clip);
    let frames = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(&m.path)
        .output()
        .unwrap();
    let n: f64 = String::from_utf8_lossy(&frames.stdout).trim().parse().unwrap();
    let total = m.info.duration.unwrap();
    let original = env.editor.snapshot().unwrap().project.media.iter().find(|x| x.id == ids[0]).unwrap().info.duration.unwrap();
    assert!((total - original).abs() < 0.1, "duración {total} (original {original})");
    assert!((n / 30.0 - total).abs() < 0.1, "{n} fotogramas para {total} s");
}

#[test]
fn processing_twice_at_once_never_reuses_a_file_name() {
    let (env, ids) = setup(&["tone_48k.wav"]);
    let a = add(&env, ids[0], 0);
    let b = add(&env, ids[0], 90);
    // Las dos a la vez (sin esperar a que termine la primera).
    let ja = env.editor.process_clip(a, ClipProcess::Reverse).unwrap();
    let jb = env.editor.process_clip(b, ClipProcess::Reverse).unwrap();
    finish(&env, ja);
    finish(&env, jb);
    let (ma, mb) = (media_of(&env, a), media_of(&env, b));
    assert_ne!(ma.path, mb.path);
    assert!(ma.path.is_file() && mb.path.is_file());
    assert_eq!(ma.fingerprint, astra_core::media::Fingerprint::compute(&ma.path).unwrap(), "el primero no se ha sobrescrito");
}

#[test]
fn a_clip_changed_during_processing_gets_nothing_and_leaves_no_file() {
    let (env, ids) = setup(&["noisy_tone.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.process_clip(clip, ClipProcess::Denoise { strength: DenoiseStrength::Medium }).unwrap();
    // Se recorta enseguida, antes de que termine el trabajo.
    env.editor.timeline_edit(TimelineOp::TrimClip { clip_id: clip, edge: astra_core::timeline::ops::Edge::End, frame: 30, ripple: false }).unwrap();
    assert!(env.editor.job_manager().wait_idle(Duration::from_secs(120)));
    assert_eq!(env.editor.job_manager().info(job).unwrap().state, JobState::Failed);
    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.project.media.len(), 1, "no entra ningún medio nuevo");
    assert_eq!(snap.project.timeline.find_clip(clip).unwrap().1.media_id(), Some(ids[0]));
    let dir = env.root.path().join("data").join("medios procesados");
    let left: Vec<_> = walk(&dir);
    assert!(left.is_empty(), "quedan archivos: {left:?}");
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.flat_map(|e| {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p)
        } else {
            vec![p]
        }
    })
    .collect()
}

#[test]
fn reversing_only_the_sound_of_a_video_makes_a_sound_file() {
    let (env, ids) = setup(&["ramp_3s.mov"]);
    let v = add(&env, ids[0], 0);
    let audio = env.editor.timeline_edit(TimelineOp::SeparateAudio { clip_ids: vec![v] }).unwrap().outcome.selection[0];
    env.editor.timeline_edit(TimelineOp::Unlink { clip_ids: vec![v] }).unwrap();
    let job = env.editor.process_clip(audio, ClipProcess::Reverse).unwrap();
    finish(&env, job);
    let m = media_of(&env, audio);
    assert!(m.path.extension().is_some_and(|e| e == "wav"), "{:?}", m.path);
    assert_eq!(media_of(&env, v).id, ids[0], "la imagen no cambia");
    // El tono del último segundo suena ahora al principio.
    assert!(rms_db(&m.path, 0.05, 0.9) > -12.0);
    assert!(rms_db(&m.path, 1.2, 2.9) < -50.0);
}

/// Muestras (mono, f32) del sonido de un archivo a 48 kHz.
fn pcm(path: &std::path::Path) -> Vec<f32> {
    let out = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-vn", "-ac", "1", "-ar", "48000", "-f", "f32le", "-"]).output().unwrap().stdout;
    out.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// Frecuencia (Hz) de un tono entre `from` y `to` segundos, contando pasos por cero.
fn tone_hz(samples: &[f32], from: f64, to: f64) -> f64 {
    let s = &samples[(from * 48000.0) as usize..(to * 48000.0) as usize];
    let crossings = s.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    crossings as f64 / 2.0 / (to - from)
}

#[test]
fn speed_curves_pick_the_right_frames_and_bend_the_sound() {
    use astra_core::timeline::speed::SpeedPreset;
    use astra_core::timeline::TimeBase;
    let (env, ids) = setup(&["ramp_3s.mov"]);
    let clip = add(&env, ids[0], 0);
    env.editor.timeline_edit(TimelineOp::SetSpeedCurve { clip_ids: vec![clip], preset: Some(SpeedPreset::Bullet) }).unwrap();
    let snap = env.editor.snapshot().unwrap();
    let tb = TimeBase::new(snap.project.settings.frame_rate);
    let c = snap.project.timeline.find_clip(clip).unwrap().1.clone();
    assert_eq!(c.duration, 90, "la curva no cambia la duración");
    let original = snap.project.media[0].path.clone();
    let out = export_all(&env, "curva.mp4");

    // Cada fotograma es el del medio que marca la curva en su centro, como en la vista
    // previa (el brillo sube 2,5 por fotograma).
    for n in [0usize, 12, 30, 45, 52, 60, 75, 89] {
        let src = (c.source_at(tb, n as f64 + 0.5) / 1e6 * 30.0 + 1e-6).floor() as usize;
        let (got, want) = (luma(&out, n), luma(&original, src.min(89)));
        assert!((got - want).abs() < 3.5, "fotograma {n}: brillo {got}, el del medio {src} es {want}");
    }
    // En el centro va muy despacio: varios fotogramas seguidos casi iguales.
    assert!((luma(&out, 44) - luma(&out, 46)).abs() < 3.0);
    assert!(luma(&out, 80) - luma(&out, 76) > 8.0, "al final vuelve a correr");

    // Dividido, la segunda parte (que empieza a mitad de un fotograma del medio) sigue igual.
    env.editor.timeline_edit(TimelineOp::Split { frame: 50, clip_ids: None }).unwrap();
    let split = export_all(&env, "curva-dividida.mp4");
    for n in [50usize, 51, 60, 75, 89] {
        assert!((luma(&split, n) - luma(&out, n)).abs() < 2.0, "fotograma {n} tras dividir");
    }

    // El tono del último segundo del medio empieza donde la curva llega a los 2 s…
    let x = (0..900).map(|i| i as f64 / 10.0).find(|&l| c.source_at(tb, l) >= 2_000_000.0).unwrap() / 30.0;
    assert!(rms_db(&out, 0.0, x - 0.1) < -50.0, "silencio antes de {x:.2} s");
    assert!(rms_db(&out, x + 0.1, 2.95) > -15.0, "tono después de {x:.2} s");
    // …y suena más agudo cuanto más rápido va (como un disco: cambia el tono).
    let samples = pcm(&out);
    let mid = (x + 2.95) / 2.0;
    let hz = tone_hz(&samples, mid - 0.06, mid + 0.06);
    let want = 440.0 * c.speed_at(mid * 30.0);
    assert!((hz - want).abs() / want < 0.08, "{hz:.0} Hz frente a {want:.0} Hz");
}

#[test]
fn mark_beats_puts_markers_on_the_rhythm() {
    let (env, ids) = setup(&["beat_120.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.mark_beats(clip, 1).unwrap();
    finish(&env, job);
    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.undo_label.as_deref(), Some("Marcar el ritmo"));
    let frames: Vec<i64> = snap.project.timeline.markers.iter().map(|m| m.frame).collect();
    // Un pulso cada 15 fotogramas (0,5 s a 30 fps) desde el 7,5.
    assert!((14..=16).contains(&frames.len()), "{frames:?}");
    for f in &frames {
        let k = ((*f as f64 - 7.5) / 15.0).round();
        assert!((*f as f64 - (7.5 + 15.0 * k)).abs() <= 1.0, "marcador en {f}: {frames:?}");
    }
    assert!(snap.project.timeline.markers.iter().all(|m| m.name == "Ritmo"));
    // Otra pasada (cada compás) no repite los que ya estaban.
    let job = env.editor.mark_beats(clip, 4).unwrap();
    finish(&env, job);
    assert_eq!(env.editor.snapshot().unwrap().project.timeline.markers.len(), frames.len());
    assert!(env.editor.mark_beats(clip, 3).is_err());
}

#[test]
fn beats_are_not_marked_if_the_clip_moved_meanwhile() {
    let (env, ids) = setup(&["beat_120.wav"]);
    let clip = add(&env, ids[0], 0);
    let job = env.editor.mark_beats(clip, 1).unwrap();
    // Mientras se analiza, se recorta: los pulsos calculados ya no están en su sitio.
    env.editor.timeline_edit(TimelineOp::Split { frame: 100, clip_ids: Some(vec![clip]) }).unwrap();
    finish(&env, job);
    assert!(env.editor.snapshot().unwrap().project.timeline.markers.is_empty());
}

#[test]
fn voice_effects_are_exported() {
    use astra_core::timeline::style::VoiceFx;
    // Tono de 0 a 1 s, silencio hasta 2,5 s y tono otra vez.
    let (env, ids) = setup(&["speech_gaps.wav"]);
    let clip = add(&env, ids[0], 0);
    let set = |v: VoiceFx| {
        env.editor
            .timeline_edit(TimelineOp::SetClipProps { clip_ids: vec![clip], enabled: None, muted: None, volume: None, audio_detached: None, audio_fade_in: None, audio_fade_out: None, eq: None, voice: Some(v) })
            .unwrap()
    };
    let dry = export_all(&env, "seco.mp4");
    assert!(rms_db(&dry, 1.05, 1.8) < -60.0, "sin efecto, la pausa es silencio");
    set(VoiceFx::Echo);
    assert_eq!(env.editor.snapshot().unwrap().undo_label.as_deref(), Some("Efecto de voz"));
    let echo = export_all(&env, "eco.mp4");
    // Las repeticiones llenan la pausa hasta 1 s + 0,84 s y después vuelve el silencio.
    assert!(rms_db(&echo, 1.05, 1.25) > -20.0, "primera repetición");
    assert!(rms_db(&echo, 1.6, 1.8) > -35.0, "tercera repetición, más baja");
    assert!(rms_db(&echo, 1.95, 2.4) < -60.0, "después, silencio");
    set(VoiceFx::Hall);
    let hall = export_all(&env, "sala.mp4");
    // La sala deja una cola que se apaga poco a poco (con un tono puro la cola fluctúa:
    // se comparan tramos largos).
    let (a, b) = (rms_db(&hall, 1.05, 1.5), rms_db(&hall, 1.9, 2.4));
    assert!(a > -35.0 && b < a - 8.0, "cola {a:.1} dB → {b:.1} dB");
}
