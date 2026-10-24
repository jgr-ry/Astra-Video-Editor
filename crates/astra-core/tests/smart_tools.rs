//! Herramientas automáticas y avanzadas con medios reales: normalizar volumen,
//! quitar silencios, dividir por planos, subtítulos, congelar fotograma y
//! capturar un fotograma.

mod common;

use astra_core::jobs::{JobId, JobState};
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
