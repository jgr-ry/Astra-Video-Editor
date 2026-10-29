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
fn color_wheels_are_exported_like_the_preview() {
    use astra_core::timeline::style::ColorWheels;
    let (env, ids) = setup(&["red_2s.mp4"]);
    let clip = add(&env, ids[0], 0, Some(30), None);
    // Sombras más rojas, medios tonos más verdes y luces con menos azul.
    let wheels = ColorWheels { lift: [0.2, 0.0, 0.0], gamma: [1.0, 1.5, 1.0], gain: [1.0, 1.0, 0.5] };
    env.editor
        .timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![clip], patch: json!({ "color": { "wheels": wheels } }), label: None })
        .unwrap();
    let saved = env.editor.snapshot().unwrap().project.timeline.find_clip(clip).unwrap().1.look.color.wheels;
    assert_eq!(saved, wheels);
    let out = export(&env, ExportFormat::Mp4H264);
    let c = px(&frame(&out, 15), 160, 90);
    let want: Vec<i32> = (0..3).map(|k| (wheels.apply(k, RED[k] as f64 / 255.0) * 255.0).round() as i32).collect();
    for k in 0..3 {
        assert!((c[k] - want[k]).abs() < 10, "canal {k}: {c:?} frente a {want:?}");
    }
    // El verde sube de verdad (de 32 a unos 60) y el azul baja a la mitad.
    assert!(c[1] > 50 && c[2] < 24, "{c:?}");
}

#[test]
fn soft_wipes_fade_across_the_edge() {
    let (env, ids) = setup(&["red_2s.mp4", "blue_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    let b = add(&env, ids[1], 30, Some(30), Some(500_000));
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::SoftWipeRight, frames: 20 }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    // A mitad (fotograma 30 = 52,5 % de la transición): azul a la izquierda, rojo a la
    // derecha y, en el borde, una mezcla gradual (sin corte seco).
    let f = frame(&out, 30);
    assert!(near(px(&f, 20, 90), BLUE, 16), "{:?}", px(&f, 20, 90));
    assert!(near(px(&f, 300, 90), RED, 16), "{:?}", px(&f, 300, 90));
    let (l, c, r) = (px(&f, 150, 90), px(&f, 168, 90), px(&f, 186, 90));
    assert!(l[2] > c[2] && c[2] > r[2] && r[0] > c[0] && c[0] > l[0], "rampa {l:?} {c:?} {r:?}");
    assert!(c[0] > 60 && c[2] > 60, "en el centro se ven los dos: {c:?}");
}

#[test]
fn clip_effects_are_exported() {
    let (env, ids) = setup(&["red_2s.mp4"]);
    let clip = add(&env, ids[0], 0, Some(30), None);
    // Mitad de tamaño (160×90 en el centro) con pulso de zoom: dos golpes por segundo.
    env.editor
        .timeline_edit(TimelineOp::UpdateLook {
            clip_ids: vec![clip],
            patch: json!({ "transform": { "scale": 0.5 }, "effect": { "kind": "zoomPulse", "intensity": 1.0, "speed": 1.0 } }),
            label: None,
        })
        .unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    // Al empezar el golpe el clip crece un 6 % y su borde izquierdo pasa de x = 80 a x ≈ 75;
    // casi al final del golpe vuelve a su tamaño.
    assert!(near(px(&frame(&out, 0), 77, 90), RED, 24), "{:?}", px(&frame(&out, 0), 77, 90));
    assert!(near(px(&frame(&out, 14), 77, 90), [0, 0, 0], 16), "{:?}", px(&frame(&out, 14), 77, 90));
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
fn keyframes_animate_position_and_volume() {
    let (env, ids) = setup(&["red_2s.mp4", "tone_48k.wav"]);
    let clip = add(&env, ids[0], 0, Some(60), None);
    // Medio tamaño, de la izquierda (x = −0,25) a la derecha (x = 0,25) en línea recta.
    env.editor
        .timeline_edit(TimelineOp::UpdateLook {
            clip_ids: vec![clip],
            patch: json!({ "transform": { "scale": 0.5 }, "keyframes": { "x": [{ "frame": 0, "value": -0.25, "ease": "linear" }, { "frame": 59, "value": 0.25, "ease": "linear" }] } }),
            label: None,
        })
        .unwrap();
    let tone = add(&env, ids[1], 0, Some(60), None);
    // El volumen baja de 1 a 0,25 entre el segundo 0 y el 1 (y se queda ahí).
    env.editor
        .timeline_edit(TimelineOp::UpdateLook {
            clip_ids: vec![tone],
            patch: json!({ "keyframes": { "volume": [{ "frame": 0, "value": 1.0, "ease": "linear" }, { "frame": 30, "value": 0.25, "ease": "linear" }] } }),
            label: None,
        })
        .unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    // Al principio el clip está a la izquierda (centro en x = 80); al final, a la derecha (x = 240).
    let first = frame(&out, 0);
    assert!(near(px(&first, 80, 90), RED, 16) && near(px(&first, 240, 90), [0, 0, 0], 10));
    let last = frame(&out, 59);
    assert!(near(px(&last, 240, 90), RED, 16) && near(px(&last, 80, 90), [0, 0, 0], 10));
    let wav = export(&env, ExportFormat::Wav);
    let early = peak(&wav, 0.0, 0.1);
    let late = peak(&wav, 1.2, 1.9);
    assert!((early - 0.5).abs() < 0.05, "al principio {early}");
    assert!((late - 0.125).abs() < 0.02, "al final {late}");
}

#[test]
fn webm_and_mp3_export_from_a_44k_project() {
    let env = TestEnv::new();
    let settings = ProjectSettings { width: W as u32, height: H as u32, sample_rate: 44_100, ..ProjectSettings::default() };
    env.editor.new_project("44k", settings).unwrap();
    let media = copy_fixtures(&["blue_2s.mp4"], &env.workdir("media"));
    env.editor.import(media, None).unwrap();
    env.wait();
    let id = env.editor.snapshot().unwrap().project.media[0].id;
    add(&env, id, 0, Some(15), None);
    for (format, ext) in [(ExportFormat::WebmVp9, "webm"), (ExportFormat::Mp3, "mp3")] {
        let out = env.workdir("out").join(format!("x.{ext}"));
        let s = ExportSettings { path: out, format, width: W as u32, height: H as u32, quality: Quality::Small, encoder: None, hardware: false, range: None };
        let started = env.editor.export(s).unwrap();
        assert!(env.editor.job_manager().wait_idle(Duration::from_secs(120)));
        let info = env.editor.job_manager().info(started.job_id).unwrap();
        assert_eq!(info.state, JobState::Succeeded, "{format:?}: {info:?}");
    }
}

#[test]
fn chroma_key_and_blend_modes_are_exported() {
    let (env, ids) = setup(&["red_2s.mp4", "greenscreen_2s.mp4", "blue_2s.mp4"]);
    let up = |id: Uuid| {
        env.editor.timeline_edit(TimelineOp::MoveClips { clip_ids: vec![id], delta: 0, track_shift: 1, shift_kind: astra_core::timeline::TrackKind::Video }).unwrap();
    };
    // La pantalla verde (con clave de color) y el azul (en «multiplicar») van en la pista de encima.
    let top = add(&env, ids[1], 0, Some(30), None);
    env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![top], patch: json!({ "chroma": { "color": "#00ff00" } }), label: None }).unwrap();
    up(top);
    let mul = add(&env, ids[2], 30, Some(30), None);
    env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![mul], patch: json!({ "blend": "multiply" }), label: None }).unwrap();
    up(mul);
    // Debajo, rojo todo el rato.
    add(&env, ids[0], 0, Some(30), None);
    add(&env, ids[0], 30, Some(30), None);
    let out = export(&env, ExportFormat::Mp4H264);
    let f = frame(&out, 15);
    // El verde desaparece (se ve el rojo de debajo) y el recuadro blanco se queda.
    assert!(near(px(&f, 20, 20), RED, 20), "fondo: {:?}", px(&f, 20, 20));
    assert!(near(px(&f, 160, 90), [255, 255, 255], 20), "sujeto: {:?}", px(&f, 160, 90));
    // Multiplicar: rojo × azul (fórmula de CSS).
    let m = px(&frame(&out, 45), 160, 90);
    let expect = [RED[0] * BLUE[0] / 255, RED[1] * BLUE[1] / 255, RED[2] * BLUE[2] / 255];
    assert!(near(m, expect, 12), "{m:?} frente a {expect:?}");
}

#[test]
fn crop_and_masks_follow_the_flip_like_the_preview() {
    let (env, ids) = setup(&["red_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    // Recortar la mitad izquierda: queda negro a la izquierda.
    env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![a], patch: json!({ "crop": { "left": 0.5 } }), label: None }).unwrap();
    let b = add(&env, ids[0], 30, Some(30), None);
    // Máscara en el cuarto izquierdo del clip, volteado: en pantalla se ve a la derecha.
    env.editor
        .timeline_edit(TimelineOp::UpdateLook {
            clip_ids: vec![b],
            patch: json!({ "transform": { "flipH": true }, "mask": { "shape": "rectangle", "cx": 0.25, "cy": 0.5, "width": 0.5, "height": 1.0, "feather": 0.0 } }),
            label: None,
        })
        .unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    let f = frame(&out, 10);
    assert!(near(px(&f, 40, 90), [0, 0, 0], 10), "recortado: {:?}", px(&f, 40, 90));
    assert!(near(px(&f, 280, 90), RED, 16));
    let f = frame(&out, 40);
    assert!(near(px(&f, 280, 90), RED, 16), "máscara volteada a la derecha: {:?}", px(&f, 280, 90));
    assert!(near(px(&f, 40, 90), [0, 0, 0], 10), "{:?}", px(&f, 40, 90));
}

#[test]
fn text_reveal_types_letter_by_letter() {
    let (env, ids) = setup(&["blue_2s.mp4"]);
    add(&env, ids[0], 0, Some(60), None);
    let text = TextSpec {
        content: "AAAA".into(),
        size: 0.4,
        color: "#ffffff".into(),
        shadow: false,
        reveal: astra_core::timeline::style::Reveal { kind: astra_core::timeline::style::RevealKind::Typewriter, frames: 30 },
        ..Default::default()
    };
    env.editor.timeline_edit(TimelineOp::AddText { text, track_id: None, start: 0, duration: Some(60), look: None }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    let whites = |f: &[u8], x0: usize, x1: usize| (x0..x1).flat_map(|x| (40..140).map(move |y| (x, y))).filter(|&(x, y)| near(px(f, x, y), [255, 255, 255], 40)).count();
    // Fotograma 5: ⌈(5,5 / 30) × 4⌉ = 1 letra → solo hay blanco a la izquierda.
    let f = frame(&out, 5);
    assert!(whites(&f, 0, 130) > 200, "primera letra: {}", whites(&f, 0, 130));
    assert_eq!(whites(&f, 190, 320), 0, "las últimas aún no");
    // Terminada la aparición, todo el texto.
    let f = frame(&out, 45);
    assert!(whites(&f, 190, 320) > 200);
}

#[test]
fn eq_presets_filter_the_exported_audio() {
    let (env, ids) = setup(&["low_60hz.wav"]);
    let clip = add(&env, ids[0], 0, Some(60), None);
    let plain = export(&env, ExportFormat::Wav);
    let before = peak(&plain, 0.5, 1.5);
    assert!((before - 0.5).abs() < 0.03, "{before}");
    env.editor
        .timeline_edit(TimelineOp::SetClipProps { clip_ids: vec![clip], enabled: None, muted: None, volume: None, audio_detached: None, audio_fade_in: None, audio_fade_out: None, eq: Some(astra_core::timeline::style::EqPreset::BassCut), voice: None })
        .unwrap();
    let cut = export(&env, ExportFormat::Wav);
    // Paso alto de 2.º orden a 120 Hz: a 60 Hz deja |H| = 0,25 / √1,0625 ≈ 0,243.
    let after = peak(&cut, 0.5, 1.5);
    assert!((after - 0.5 * 0.2425).abs() < 0.02, "{after}");
}

#[test]
fn color_and_gradient_backgrounds_are_exported() {
    let env = TestEnv::new();
    let settings = ProjectSettings { width: W as u32, height: H as u32, ..ProjectSettings::default() };
    env.editor.new_project("Fondos", settings).unwrap();
    use astra_core::timeline::style::{Fill, FillKind};
    let grad = Fill { kind: FillKind::Linear, color: "#e02020".into(), color2: "#2040e0".into(), angle: 90.0 };
    let r = env.editor.timeline_edit(TimelineOp::AddFill { fill: grad, track_id: None, start: 0, duration: Some(30) }).unwrap();
    let id = r.outcome.selection[0];
    assert_eq!(r.snapshot.project.timeline.tracks[0].clips[0].id, id, "el fondo va en la pista de abajo");
    let solid = Fill { kind: FillKind::Solid, color: "#20c040".into(), ..Default::default() };
    env.editor.timeline_edit(TimelineOp::AddFill { fill: solid, track_id: None, start: 30, duration: Some(30) }).unwrap();
    let out = export(&env, ExportFormat::Mp4H264);
    let f = frame(&out, 10);
    assert!(near(px(&f, 1, 90), RED, 16), "{:?}", px(&f, 1, 90));
    assert!(near(px(&f, 318, 90), BLUE, 16), "{:?}", px(&f, 318, 90));
    let mid = px(&f, 160, 90);
    assert!(near(mid, [(RED[0] + BLUE[0]) / 2, (RED[1] + BLUE[1]) / 2, (RED[2] + BLUE[2]) / 2], 14), "{mid:?}");
    assert!(near(px(&frame(&out, 45), 160, 90), [32, 192, 64], 14));
    // Cambiar el fondo con un parche.
    env.editor.timeline_edit(TimelineOp::UpdateFill { clip_id: id, patch: json!({ "kind": "radial" }) }).unwrap();
    let c = env.editor.snapshot().unwrap().project.timeline.find_clip(id).unwrap().1.clone();
    assert_eq!(c.fill().unwrap().kind, FillKind::Radial);
}

/// LUT que invierte los colores (2³).
const INVERT_CUBE: &str = "TITLE \"Invertir\"\nLUT_3D_SIZE 2\n1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n";

#[test]
fn luts_are_exported_before_the_color_adjustments() {
    let (env, ids) = setup(&["red_2s.mp4", "still.png"]);
    let cube = env.workdir("luts").join("Invertir.cube");
    std::fs::write(&cube, INVERT_CUBE).unwrap();
    let (lut, _) = env.editor.import_lut(&cube).unwrap();
    // Importar el mismo archivo otra vez no lo duplica.
    assert_eq!(env.editor.import_lut(&cube).unwrap().0, lut);
    let table = env.editor.lut_table(lut).unwrap();
    assert_eq!((table.size, table.rgb.len()), (2, 24));
    let clip = add(&env, ids[0], 0, Some(30), None);
    let set = |patch: serde_json::Value| env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![clip], patch, label: None }).unwrap();
    set(json!({ "lut": { "id": lut, "intensity": 1.0 } }));
    let inverted = frame(&export(&env, ExportFormat::Mp4H264), 10);
    assert!(near(px(&inverted, W / 2, H / 2), [255 - RED[0], 255 - RED[1], 255 - RED[2]], 6), "{:?}", px(&inverted, W / 2, H / 2));
    // A media intensidad, el gris medio (sea cual sea el color de entrada); el brillo
    // va DESPUÉS de la LUT, así que lo aclara (antes, seguiría en el gris medio).
    set(json!({ "lut": { "id": lut, "intensity": 0.5 }, "color": { "brightness": 1.5 } }));
    let half = frame(&export(&env, ExportFormat::Mp4H264), 10);
    assert!(near(px(&half, W / 2, H / 2), [192, 192, 192], 6), "{:?}", px(&half, W / 2, H / 2));
    // Un texto con una LUT (pegada desde un clip) y un clip con una LUT que ya no está en
    // el proyecto: las dos se ignoran, como en la vista previa.
    let title = env.editor.timeline_edit(TimelineOp::AddText { text: TextSpec::default(), track_id: None, start: 0, duration: Some(30), look: None }).unwrap().outcome.selection[0];
    env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![title], patch: json!({ "lut": { "id": Uuid::new_v4(), "intensity": 1.0 } }), label: None }).unwrap();
    export(&env, ExportFormat::Mp4H264);
    // Si falta el archivo, la exportación lo dice antes de empezar.
    std::fs::remove_file(&cube).unwrap();
    let out = env.workdir("out").join("sin-lut.mp4");
    let s = ExportSettings { path: out, format: ExportFormat::Mp4H264, width: W as u32, height: H as u32, quality: Quality::High, encoder: None, hardware: false, range: None };
    let e = env.editor.export(s).unwrap_err().to_string();
    assert!(e.contains("Invertir"), "{e}");
    // Quitar la LUT del proyecto la quita de los clips (en un paso de deshacer).
    env.editor.remove_lut(lut).unwrap();
    let snap = env.editor.snapshot().unwrap();
    assert!(snap.project.luts.is_empty());
    assert!(snap.project.timeline.find_clip(clip).unwrap().1.look.lut.is_none());
    env.editor.undo().unwrap();
    assert!(env.editor.snapshot().unwrap().project.timeline.find_clip(clip).unwrap().1.look.lut.is_some());
    // Un archivo que no es una LUT 3D no se importa.
    let bad = env.workdir("luts").join("mal.cube");
    std::fs::write(&bad, "LUT_1D_SIZE 2\n0 0 0\n1 1 1\n").unwrap();
    assert!(env.editor.import_lut(&bad).unwrap_err().to_string().contains("1D"));
}

/// Pico de una banda de frecuencias (para separar dos tonos mezclados).
fn band_peak(wav: &Path, from_s: f64, to_s: f64, filter: &str) -> f64 {
    // Se empieza a filtrar un poco antes y se descarta ese trozo (el arranque del filtro).
    let lead = from_s.min(0.2);
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{}", from_s - lead), "-t", &format!("{}", to_s - from_s + lead), "-i"])
        .arg(wav)
        .args(["-af", &format!("{filter},atrim=start={lead}"), "-f", "s16le", "-ac", "1", "-"])
        .output()
        .unwrap();
    out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs() as f64 / 32768.0).fold(0.0, f64::max)
}

#[test]
fn audio_crossfades_mix_both_clips_with_constant_power() {
    // Tono de 440 Hz y después uno de 60 Hz, con un fundido cruzado de 1 s centrado en el corte (1,5 s).
    let (env, ids) = setup(&["tone_48k.wav", "low_60hz.wav"]);
    let a = add(&env, ids[0], 0, Some(45), Some(0));
    let b = add(&env, ids[1], 45, Some(45), Some(500_000));
    let snap = env.editor.snapshot().unwrap();
    let audio_track = snap.project.timeline.find_clip(a).unwrap().0.id;
    assert_eq!(snap.project.timeline.find_clip(b).unwrap().0.id, audio_track);
    // Se pide una cortinilla, pero en una pista de audio siempre es un fundido cruzado.
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::WipeLeft, frames: 30 }).unwrap();
    let tr = env.editor.snapshot().unwrap().project.timeline.track(audio_track).unwrap().transitions[0].clone();
    assert_eq!(tr.kind, TransitionKind::Dissolve);
    let wav = export(&env, ExportFormat::Wav);
    let hi = |f: f64, t: f64| band_peak(&wav, f, t, "highpass=f=250,highpass=f=250");
    let lo = |f: f64, t: f64| band_peak(&wav, f, t, "lowpass=f=120,lowpass=f=120");
    // Antes de la transición, solo el primero; después, solo el segundo. Esos niveles
    // (con lo que quitan los filtros) son la referencia de cada tono entero.
    let (full_hi, full_lo) = (hi(0.2, 0.9), lo(2.1, 2.9));
    assert!(full_hi > 0.4 && full_lo > 0.4, "{full_hi} {full_lo}");
    assert!(lo(0.2, 0.9) < 0.03, "{}", lo(0.2, 0.9));
    assert!(hi(2.1, 2.9) < 0.03, "{}", hi(2.1, 2.9));
    // En el centro, cada uno a √½ (potencia constante); a un cuarto, cos(π/8) y sin(π/8).
    let ratio = |v: f64, full: f64| v / full;
    let half = std::f64::consts::FRAC_1_SQRT_2;
    assert!((ratio(hi(1.47, 1.53), full_hi) - half).abs() < 0.06, "sale: {}", ratio(hi(1.47, 1.53), full_hi));
    assert!((ratio(lo(1.45, 1.55), full_lo) - half).abs() < 0.08, "entra: {}", ratio(lo(1.45, 1.55), full_lo));
    assert!((ratio(hi(1.23, 1.27), full_hi) - (std::f64::consts::PI / 8.0).cos()).abs() < 0.06, "{}", ratio(hi(1.23, 1.27), full_hi));
    assert!((ratio(lo(1.20, 1.30), full_lo) - (std::f64::consts::PI / 8.0).sin()).abs() < 0.08, "{}", ratio(lo(1.20, 1.30), full_lo));
}

#[test]
fn capcut_style_transitions_are_exported_like_the_preview() {
    let (env, ids) = setup(&["red_2s.mp4", "blue_2s.mp4", "greenscreen_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    let b = add(&env, ids[1], 30, Some(30), Some(500_000));
    let c = add(&env, ids[0], 60, Some(30), Some(500_000));
    let d = add(&env, ids[1], 90, Some(30), Some(500_000));
    let e = add(&env, ids[0], 120, Some(30), Some(500_000));
    let tr = |l, r, kind| env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: l, right_clip_id: r, kind, frames: 20 }).unwrap();
    tr(a, b, TransitionKind::SwipeLeft);
    tr(b, c, TransitionKind::LightLeak);
    tr(c, d, TransitionKind::FlipH);
    tr(d, e, TransitionKind::Heart);
    let out = export(&env, ExportFormat::Mp4H264);
    // Barrido al 52,5 %: el rojo sale por la izquierda y el corte, en x ≈ 137, está
    // desenfocado solo en horizontal (los dos colores mezclados en el borde).
    let f = frame(&out, 30);
    assert!(near(px(&f, 40, 90), RED, 16), "{:?}", px(&f, 40, 90));
    assert!(near(px(&f, 280, 90), BLUE, 16), "{:?}", px(&f, 280, 90));
    // (Cada clip se desenfoca por separado, como en la vista previa: en el borde los
    // dos quedan medio transparentes sobre el fondo negro.)
    let edge = px(&f, 137, 90);
    assert!(edge[0] > 40 && edge[2] > 40 && edge[0] < 180 && edge[2] < 180, "borde mezclado {edge:?}");
    assert!(near(px(&f, 137, 10), edge, 12), "igual arriba que en medio: el desenfoque no es vertical");
    // Fuga de luz: una mancha cálida (mucho verde y rojo) sobre la mezcla de azul y rojo.
    let f = frame(&out, 60);
    let lit = px(&f, 171, 54);
    assert!(lit[1] > 120 && lit[0] > 200, "luz {lit:?}");
    // Volteo al 22,5 %: el rojo, aplastado en horizontal, deja negro a los lados.
    let f = frame(&out, 84);
    assert!(near(px(&f, 10, 90), [0, 0, 0], 16), "{:?}", px(&f, 10, 90));
    assert!(near(px(&f, 160, 90), RED, 16), "{:?}", px(&f, 160, 90));
    // Corazón al 30 %: el rojo entrante en el centro y el azul saliente en las esquinas.
    let f = frame(&out, 116);
    assert!(near(px(&f, 160, 100), RED, 16), "{:?}", px(&f, 160, 100));
    assert!(near(px(&f, 4, 4), BLUE, 16) && near(px(&f, 315, 175), BLUE, 16));

    // Separación de colores: en el centro del fundido entre dos clips de pantalla verde con
    // un recuadro blanco, el rojo se va a la izquierda del recuadro y el azul a la derecha.
    let (env, ids) = setup(&["greenscreen_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(30), None);
    let b = add(&env, ids[0], 30, Some(30), Some(500_000));
    env.editor.timeline_edit(TimelineOp::AddTransition { left_clip_id: a, right_clip_id: b, kind: TransitionKind::RgbSplit, frames: 20 }).unwrap();
    let f = frame(&export(&env, ExportFormat::Mp4H264), 30);
    let left = px(&f, 113, 90);
    let right = px(&f, 207, 90);
    assert!(left[0] > 200 && left[1] > 200 && left[2] < 60, "amarillo a la izquierda {left:?}");
    assert!(right[0] < 60 && right[1] > 200 && right[2] > 200, "cian a la derecha {right:?}");
}

#[test]
fn new_clip_animations_are_exported() {
    let (env, ids) = setup(&["red_2s.mp4", "greenscreen_2s.mp4"]);
    let a = add(&env, ids[0], 0, Some(60), None);
    let b = add(&env, ids[1], 60, Some(60), None);
    let look = |clip, patch: serde_json::Value| env.editor.timeline_edit(TimelineOp::UpdateLook { clip_ids: vec![clip], patch, label: None }).unwrap();
    look(a, json!({ "animIn": { "kind": "rotate", "frames": 30 } }));
    look(b, json!({ "animIn": { "kind": "blurIn", "frames": 30 } }));
    let out = export(&env, ExportFormat::Mp4H264);
    // Girar: a los 9 fotogramas está girado ~57° y más pequeño: las esquinas, negras.
    let f = frame(&out, 9);
    assert!(near(px(&f, 5, 5), [0, 0, 0], 20), "{:?}", px(&f, 5, 5));
    // (Y aún medio transparente: aparece a la vez que gira.)
    let c = px(&f, 160, 90);
    assert!(c[0] > 100 && c[1] < 50 && c[2] < 50, "{c:?}");
    assert!(near(px(&frame(&out, 40), 5, 5), RED, 16), "en su sitio al terminar");
    // Desenfocar: al principio, el borde del recuadro blanco está difuminado; al final, nítido.
    let edge = |f: &[u8]| px(f, 122, 90)[0];
    let soft = edge(&frame(&out, 63));
    let sharp = edge(&frame(&out, 100));
    assert!(soft < sharp - 40, "borde difuminado {soft} frente a {sharp}");
}
