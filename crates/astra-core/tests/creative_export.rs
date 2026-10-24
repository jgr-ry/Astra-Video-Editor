//! Las herramientas creativas se exportan como se ven: textos, transiciones,
//! transformaciones, color, velocidad y fundidos, comprobados píxel a píxel.

mod common;

use astra_core::jobs::JobState;
use astra_core::project::ProjectSettings;
use astra_core::render::presets::{ExportFormat, Quality};
use astra_core::render::ExportSettings;
use astra_core::timeline::ops::{NewClip, PlaceMode, TimelineOp};
use astra_core::timeline::style::{TextSpec, TransitionKind};
use common::{copy_fixtures, TestEnv};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use uuid::Uuid;

const W: usize = 320;
const H: usize = 180;

fn setup(names: &[&str]) -> (TestEnv, Vec<Uuid>) {
    let env = TestEnv::new();
    let settings = ProjectSettings { width: W as u32, height: H as u32, ..ProjectSettings::default() };
    env.editor.new_project("Creativo", settings).unwrap();
    let media = copy_fixtures(names, &env.workdir("media"));
    env.editor.import(media, None).unwrap();
    env.wait();
    let snap = env.editor.snapshot().unwrap();
    let ids = names.iter().map(|n| snap.project.media.iter().find(|m| m.name == *n).unwrap().id).collect();
    (env, ids)
}

fn add(env: &TestEnv, media_id: Uuid, start: i64, duration: Option<i64>, source_in_us: Option<i64>) -> Uuid {
    let r = env
        .editor
        .timeline_edit(TimelineOp::AddClips {
            items: vec![NewClip { media_id, track_id: None, start: Some(start), source_in_us, duration }],
            mode: PlaceMode::Overwrite,
        })
        .unwrap();
    r.outcome.selection[0]
}

fn export(env: &TestEnv, format: ExportFormat) -> PathBuf {
    let out = env.workdir("out").join(format!("x.{}", if format == ExportFormat::Wav { "wav" } else { "mp4" }));
    let s = ExportSettings { path: out, format, width: W as u32, height: H as u32, quality: Quality::High, encoder: None, hardware: false, range: None };
    let started = env.editor.export(s).unwrap();
    assert!(env.editor.job_manager().wait_idle(Duration::from_secs(120)));
    let info = env.editor.job_manager().info(started.job_id).unwrap();
    assert_eq!(info.state, JobState::Succeeded, "{info:?}");
    started.path
}

fn frame(path: &Path, f: usize) -> Vec<u8> {
    // Selección exacta por número de fotograma (sin depender de la búsqueda por tiempo).
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vf", &format!("select=eq(n\\,{f})"), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    assert_eq!(out.stdout.len(), W * H * 3, "fotograma {f}");
    out.stdout
}

fn px(fr: &[u8], x: usize, y: usize) -> [i32; 3] {
    let i = (y * W + x) * 3;
    [fr[i] as i32, fr[i + 1] as i32, fr[i + 2] as i32]
}

fn near(a: [i32; 3], b: [i32; 3], tol: i32) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() <= tol)
}

const RED: [i32; 3] = [224, 32, 32];
const BLUE: [i32; 3] = [32, 64, 224];

#[test]
fn dissolve_mixes_both_clips_at_the_cut() {
    let (env, ids) = setup(&["red_2s.mp4", "blue_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    // El azul empieza 0,5 s dentro de su medio: tiene material para la transición.
    let b = add(&env, ids[1], 30, Some(30), Some(500_000));
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::Dissolve, frames: 20 }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    assert!(near(px(&frame(&out, 5), 160, 90), RED, 12));
    assert!(near(px(&frame(&out, 55), 160, 90), BLUE, 12));
    // En el corte (mitad de la transición) la mezcla está a medio camino.
    let mid = px(&frame(&out, 30), 160, 90);
    let expect = [(RED[0] + BLUE[0]) / 2, (RED[1] + BLUE[1]) / 2, (RED[2] + BLUE[2]) / 2];
    assert!(near(mid, expect, 20), "mitad {mid:?}, se esperaba ≈ {expect:?}");
}

#[test]
fn transform_color_and_fades_render_like_the_preview() {
    let (env, ids) = setup(&["red_2s.mp4"]);
    let clip = add(&env, ids[0], 0, Some(60), None);
    // Mitad de tamaño, desplazado a la derecha, en blanco y negro, con fundido de entrada.
    env.editor
        .timeline_edit(TimelineOp::UpdateLook {
            clip_ids: vec![clip],
            patch: json!({ "transform": { "scale": 0.5, "x": 0.25 }, "color": { "saturation": 0.0 }, "fadeIn": 10 }),
            label: None,
        })
        .unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    let f = frame(&out, 30);
    // El clip ocupa 160×90 centrado en (240, 90): fuera de él, negro.
    assert!(near(px(&f, 40, 90), [0, 0, 0], 8));
    let c = px(&f, 240, 90);
    assert!((c[0] - c[1]).abs() < 8 && (c[1] - c[2]).abs() < 8, "gris: {c:?}");
    // Luminancia Rec.709 del rojo (como saturate(0) en el navegador).
    let luma = 0.213 * 224.0 + 0.715 * 32.0 + 0.072 * 32.0;
    assert!((c[0] as f64 - luma).abs() < 14.0, "{c:?} frente a {luma}");
    // Fundido de entrada: el primer fotograma es casi negro.
    assert!(px(&frame(&out, 0), 240, 90)[0] < 20);
}

#[test]
fn text_and_speed_are_exported() {
    let (env, ids) = setup(&["blue_2s.mp4"]);
    let clip = add(&env, ids[0], 0, None, None);
    env.editor.timeline_edit(TimelineOp::SetSpeed { clip_ids: vec![clip], speed: 2.0 }).unwrap();
    assert_eq!(env.editor.snapshot().unwrap().project.timeline.duration(), 30, "2 s a doble velocidad = 1 s");
    let text = TextSpec { content: "AAAA".into(), size: 0.4, color: "#ffffff".into(), shadow: false, ..Default::default() };
    env.editor.timeline_edit(TimelineOp::AddText { text, track_id: None, start: 0, duration: Some(30), look: None }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    let f = frame(&out, 15);
    // Fondo azul en el borde y texto blanco en el centro.
    assert!(near(px(&f, 5, 5), BLUE, 14));
    let white = (60..260).flat_map(|x| (60..120).map(move |y| (x, y))).filter(|&(x, y)| near(px(&f, x, y), [255, 255, 255], 30)).count();
    assert!(white > 500, "píxeles blancos del texto: {white}");
}

#[test]
fn shaped_transitions_are_exported_like_the_preview() {
    let (env, ids) = setup(&["red_2s.mp4", "blue_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    let b = add(&env, ids[1], 30, Some(30), Some(500_000));
    let c = add(&env, ids[0], 60, Some(30), Some(500_000));
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::BlindsV, frames: 20 }).unwrap();
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: b, right_clip_id: c, kind: TransitionKind::ClockWipe, frames: 20 }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    // Persianas al 52,5 %: cada banda de 40 px muestra el azul en sus primeros 21 px.
    let f = frame(&out, 30);
    assert!(near(px(&f, 8, 90), BLUE, 16), "{:?}", px(&f, 8, 90));
    assert!(near(px(&f, 36, 90), RED, 16), "{:?}", px(&f, 36, 90));
    assert!(near(px(&f, 48, 90), BLUE, 16), "segunda banda {:?}", px(&f, 48, 90));
    // Reloj al 52,5 % (≈189°): el cuadrante superior derecho ya es rojo; el superior izquierdo aún azul.
    let f = frame(&out, 60);
    assert!(near(px(&f, 240, 45), RED, 16), "{:?}", px(&f, 240, 45));
    assert!(near(px(&f, 80, 45), BLUE, 16), "{:?}", px(&f, 80, 45));
}

#[test]
fn blurred_and_rotating_transitions_are_exported() {
    let (env, ids) = setup(&["red_2s.mp4", "blue_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    let b = add(&env, ids[1], 30, Some(30), Some(500_000));
    let c = add(&env, ids[0], 60, Some(30), Some(500_000));
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::BlurDissolve, frames: 20 }).unwrap();
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: b, right_clip_id: c, kind: TransitionKind::Spin, frames: 20 }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    // Fundido desenfocado: en el centro (lejos de los bordes) es una mezcla como el encadenado.
    let mid = px(&frame(&out, 30), 160, 90);
    let expect = [(RED[0] + BLUE[0]) / 2, (RED[1] + BLUE[1]) / 2, (RED[2] + BLUE[2]) / 2];
    assert!(near(mid, expect, 24), "mitad {mid:?}, se esperaba ≈ {expect:?}");
    // Giro: al principio el rojo entrante es pequeño en el centro y el azul sigue en las esquinas.
    let f = frame(&out, 52);
    assert!(near(px(&f, 5, 5), BLUE, 16), "{:?}", px(&f, 5, 5));
    assert!(near(px(&frame(&out, 75), 5, 5), RED, 16));
}
