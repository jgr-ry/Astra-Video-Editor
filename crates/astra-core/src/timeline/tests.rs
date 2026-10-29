//! Pruebas de las operaciones de la línea de tiempo.

use super::ops::*;
use super::*;
use crate::media::MediaKind;
use serde_json::json;
use std::collections::HashSet;

const FPS30: Rational = Rational { num: 30, den: 1 };

struct Fx {
    tl: Timeline,
    media: MediaLookup,
    video10: Uuid, // vídeo de 10 s con audio
    video4: Uuid,  // vídeo de 4 s sin audio
    audio20: Uuid, // audio de 20 s
    image: Uuid,
}

impl Fx {
    fn new() -> Self {
        let (video10, video4, audio20, image) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut media = MediaLookup::new();
        media.insert(video10, MediaLimits { kind: MediaKind::Video, duration_us: Some(10_000_000), has_audio: true });
        media.insert(video4, MediaLimits { kind: MediaKind::Video, duration_us: Some(4_000_000), has_audio: false });
        media.insert(audio20, MediaLimits { kind: MediaKind::Audio, duration_us: Some(20_000_000), has_audio: true });
        media.insert(image, MediaLimits { kind: MediaKind::Image, duration_us: None, has_audio: false });
        Self { tl: Timeline::with_default_tracks(), media, video10, video4, audio20, image }
    }

    fn run(&mut self, op: TimelineOp) -> Result<OpOutcome> {
        let ctx = Ctx { media: &self.media, tb: TimeBase::new(FPS30) };
        let mut copy = self.tl.clone();
        let r = apply(&mut copy, op, &ctx);
        if r.is_ok() {
            self.tl = copy; // igual que Session::mutate: solo se aplica si todo fue bien
        }
        r
    }

    fn ok(&mut self, op: TimelineOp) -> OpOutcome {
        self.run(op).unwrap_or_else(|e| panic!("operación fallida: {e}"))
    }

    fn v1(&self) -> Uuid {
        self.tl.tracks_of(TrackKind::Video).next().unwrap().id
    }

    fn a1(&self) -> Uuid {
        self.tl.tracks_of(TrackKind::Audio).next().unwrap().id
    }

    fn add(&mut self, media: Uuid, start: Frame, mode: PlaceMode) -> Uuid {
        self.ok(TimelineOp::AddClips { items: vec![NewClip { media_id: media, track_id: None, start: Some(start), source_in_us: None, duration: None }], mode }).selection[0]
    }

    fn add_trimmed(&mut self, media: Uuid, start: Frame, duration: Frame, source_in_us: i64) -> Uuid {
        self.ok(TimelineOp::AddClips {
            items: vec![NewClip { media_id: media, track_id: None, start: Some(start), source_in_us: Some(source_in_us), duration: Some(duration) }],
            mode: PlaceMode::Overwrite,
        })
        .selection[0]
    }

    /// (inicio, duración, punto de entrada en ms) de los clips de una pista.
    fn spans(&self, track: Uuid) -> Vec<(Frame, Frame, i64)> {
        self.tl.track(track).unwrap().clips.iter().map(|c| (c.start, c.duration, c.source_in_us / 1000)).collect()
    }

    fn clip(&self, id: Uuid) -> Clip {
        self.tl.find_clip(id).unwrap().1.clone()
    }
}

#[test]
fn adds_clips_with_natural_durations_on_matching_tracks() {
    let mut f = Fx::new();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    let a = f.add(f.audio20, 0, PlaceMode::Overwrite);
    let i = f.add(f.image, 300, PlaceMode::Overwrite);
    assert_eq!(f.clip(v).duration, 300);
    assert_eq!(f.clip(a).duration, 600);
    assert_eq!(f.clip(i).duration, 150, "imagen: 5 s");
    assert_eq!(f.tl.find_clip(a).unwrap().0.kind, TrackKind::Audio);
    assert_eq!(f.tl.duration(), 600);

    // Sin posición: van una detrás de otra al final de la pista.
    let out = f.ok(TimelineOp::AddClips {
        items: vec![
            NewClip { media_id: f.video4, track_id: None, start: None, source_in_us: None, duration: None },
            NewClip { media_id: f.video4, track_id: None, start: None, source_in_us: None, duration: None },
        ],
        mode: PlaceMode::Overwrite,
    });
    assert_eq!(f.clip(out.selection[0]).start, 450);
    assert_eq!(f.clip(out.selection[1]).start, 570);
}

#[test]
fn rejects_media_on_the_wrong_kind_of_track() {
    let mut f = Fx::new();
    let a1 = f.a1();
    let e = f.run(TimelineOp::AddClips { items: vec![NewClip { media_id: f.video10, track_id: Some(a1), start: Some(0), source_in_us: None, duration: None }], mode: PlaceMode::Overwrite });
    assert!(e.is_err());
    assert!(f.tl.clips().next().is_none(), "nada cambia si falla");
}

#[test]
fn overwrite_trims_splits_and_removes_what_is_underneath() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let base = f.add(f.video10, 0, PlaceMode::Overwrite); // 0–300
    // Encima, en medio: parte el clip en dos y ajusta el punto de entrada de la derecha.
    f.add_trimmed(f.video4, 100, 50, 0);
    assert_eq!(f.spans(v1), vec![(0, 100, 0), (100, 50, 0), (150, 150, 5000)]);
    assert_eq!(f.clip(base).duration, 100);
    // Tapa el final de uno y el principio de otro.
    f.add_trimmed(f.video4, 80, 90, 0);
    assert_eq!(f.spans(v1), vec![(0, 80, 0), (80, 90, 0), (170, 130, 5666)]);
    // Cubre por completo: desaparecen.
    f.add_trimmed(f.video10, 0, 300, 0);
    assert_eq!(f.spans(v1), vec![(0, 300, 0)]);
}

#[test]
fn insert_pushes_later_clips_and_splits_the_one_under_the_point() {
    let mut f = Fx::new();
    let v1 = f.v1();
    f.add(f.video10, 0, PlaceMode::Overwrite); // 0–300
    f.add(f.video4, 300, PlaceMode::Overwrite); // 300–420
    f.add(f.video4, 150, PlaceMode::Insert); // 120 fotogramas en 150
    assert_eq!(f.spans(v1), vec![(0, 150, 0), (150, 120, 0), (270, 150, 5000), (420, 120, 0)]);
}

#[test]
fn move_respects_zero_overwrites_destination_and_creates_tracks() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let a = f.add(f.video10, 0, PlaceMode::Overwrite);
    let b = f.add(f.video4, 300, PlaceMode::Overwrite);
    // No se puede ir antes del fotograma 0: se limita.
    f.ok(TimelineOp::MoveClips { clip_ids: vec![b], delta: -1000, track_shift: 0, shift_kind: TrackKind::Video });
    assert_eq!(f.clip(b).start, 0);
    assert_eq!(f.spans(v1), vec![(0, 120, 0), (120, 180, 4000)], "sobrescribe el comienzo de «a»");
    assert_eq!(f.clip(a).source_in_us, 4_000_000);

    // Subir de pista crea V2 automáticamente.
    f.ok(TimelineOp::MoveClips { clip_ids: vec![b], delta: 30, track_shift: 1, shift_kind: TrackKind::Video });
    let v2 = f.tl.tracks_of(TrackKind::Video).nth(1).unwrap().id;
    assert_eq!(f.tl.track(v2).unwrap().name, "Vídeo 2");
    assert_eq!(f.spans(v2), vec![(30, 120, 0)]);
}

#[test]
fn trim_clamps_to_material_and_neighbours() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let a = f.add_trimmed(f.video10, 0, 150, 2_000_000); // usa 2–7 s
    let b = f.add(f.video4, 200, PlaceMode::Overwrite); // 200–320
    // Alargar el final de «a» se detiene en «b».
    f.ok(TimelineOp::TrimClip { clip_id: a, edge: Edge::End, frame: 1000, ripple: false });
    assert_eq!(f.clip(a).duration, 200);
    // Alargar el principio: solo hay 2 s de material antes (60 fotogramas), y no antes de 0.
    f.ok(TimelineOp::MoveClips { clip_ids: vec![a], delta: 0, track_shift: 0, shift_kind: TrackKind::Video });
    f.ok(TimelineOp::TrimClip { clip_id: b, edge: Edge::Start, frame: 0, ripple: false });
    assert_eq!(f.clip(b).start, 200, "«b» no puede invadir «a» ni tiene material previo");
    // Acortar el principio ajusta el punto de entrada.
    f.ok(TimelineOp::TrimClip { clip_id: b, edge: Edge::Start, frame: 230, ripple: false });
    assert_eq!((f.clip(b).start, f.clip(b).duration, f.clip(b).source_in_us), (230, 90, 1_000_000));
    // El final de «b» no puede pasar de su material (4 s).
    f.ok(TimelineOp::TrimClip { clip_id: b, edge: Edge::End, frame: 10_000, ripple: false });
    assert_eq!(f.clip(b).end(), 230 + 90);
    assert_eq!(f.spans(v1).len(), 2);
}

#[test]
fn ripple_trim_moves_everything_after() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let a = f.add_trimmed(f.video10, 0, 100, 0);
    f.add(f.video4, 100, PlaceMode::Overwrite);
    f.ok(TimelineOp::TrimClip { clip_id: a, edge: Edge::End, frame: 160, ripple: true });
    assert_eq!(f.spans(v1), vec![(0, 160, 0), (160, 120, 0)]);
    f.ok(TimelineOp::TrimClip { clip_id: a, edge: Edge::End, frame: 40, ripple: true });
    assert_eq!(f.spans(v1), vec![(0, 40, 0), (40, 120, 0)]);
    // Ripple en el inicio: el clip queda en su sitio y cambia su contenido.
    f.ok(TimelineOp::TrimClip { clip_id: a, edge: Edge::Start, frame: 10, ripple: true });
    assert_eq!(f.spans(v1), vec![(0, 30, 333), (30, 120, 0)]);
}

#[test]
fn split_keeps_source_continuity_and_links() {
    let mut f = Fx::new();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    let audio = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v] }).selection[0];
    assert!(f.clip(v).audio_detached);
    assert_eq!(f.clip(v).link_id, f.clip(audio).link_id);

    let right = f.ok(TimelineOp::Split { frame: 90, clip_ids: Some(vec![v]) }).selection;
    assert_eq!(right.len(), 2, "se divide también el audio vinculado");
    let rv = right.iter().map(|id| f.clip(*id)).find(|c| c.audio_detached).unwrap();
    let ra = right.iter().map(|id| f.clip(*id)).find(|c| !c.audio_detached).unwrap();
    assert_eq!((rv.start, rv.duration, rv.source_in_us), (90, 210, 3_000_000));
    assert_eq!(ra.link_id, rv.link_id, "las mitades derechas siguen vinculadas entre sí");
    assert_ne!(ra.link_id, f.clip(v).link_id, "pero no con las izquierdas");
    // Sin clips indicados: divide todo lo que hay bajo el cabezal.
    let all = f.ok(TimelineOp::Split { frame: 30, clip_ids: None }).selection;
    assert_eq!(all.len(), 2);
    assert!(f.run(TimelineOp::Split { frame: 5000, clip_ids: None }).is_err());
}

#[test]
fn delete_and_ripple_delete_keep_linked_clips_in_sync() {
    let mut f = Fx::new();
    let (v1, a1) = (f.v1(), f.a1());
    let first = f.add_trimmed(f.video10, 0, 60, 0);
    let second = f.add_trimmed(f.video10, 60, 90, 2_000_000);
    f.ok(TimelineOp::SeparateAudio { clip_ids: vec![first, second] });
    f.ok(TimelineOp::DeleteClips { clip_ids: vec![first], ripple: true });
    assert_eq!(f.spans(v1), vec![(0, 90, 2000)]);
    assert_eq!(f.spans(a1), vec![(0, 90, 2000)], "el audio vinculado también se cierra");
    f.ok(TimelineOp::DeleteClips { clip_ids: vec![second], ripple: false });
    assert!(f.tl.clips().next().is_none(), "borra también el audio vinculado");
}

#[test]
fn close_gap_and_slip_and_roll() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let a = f.add_trimmed(f.video10, 0, 60, 1_000_000);
    let b = f.add_trimmed(f.video10, 100, 60, 5_000_000);
    f.ok(TimelineOp::CloseGap { track_id: v1, frame: 80 });
    assert_eq!(f.spans(v1), vec![(0, 60, 1000), (60, 60, 5000)]);
    assert!(f.run(TimelineOp::CloseGap { track_id: v1, frame: 10 }).is_err(), "no es un hueco");

    // Slip: mueve el contenido sin mover el clip, dentro del material (10 s - 2 s visibles).
    f.ok(TimelineOp::Slip { clip_id: a, delta_us: -5_000_000 });
    assert_eq!(f.clip(a).source_in_us, 0);
    f.ok(TimelineOp::Slip { clip_id: a, delta_us: 50_000_000 });
    assert_eq!(f.clip(a).source_in_us, 8_000_000);

    // Roll: el punto de edición se mueve; la suma de duraciones se mantiene.
    f.ok(TimelineOp::Slip { clip_id: a, delta_us: -8_000_000 });
    f.ok(TimelineOp::Roll { left_clip_id: a, right_clip_id: b, frame: 90 });
    assert_eq!(f.spans(v1), vec![(0, 90, 0), (90, 30, 6000)]);
}

#[test]
fn duplicate_and_paste_recreate_links() {
    let mut f = Fx::new();
    let (v1, a1) = (f.v1(), f.a1());
    let v = f.add_trimmed(f.video10, 0, 60, 0);
    f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v] });
    let dup = f.ok(TimelineOp::DuplicateClips { clip_ids: vec![v] }).selection;
    assert_eq!(dup.len(), 2);
    assert_eq!(f.spans(v1), vec![(0, 60, 0), (60, 60, 0)]);
    assert_eq!(f.spans(a1), vec![(0, 60, 0), (60, 60, 0)]);
    let links: HashSet<_> = dup.iter().map(|id| f.clip(*id).link_id).collect();
    assert_eq!(links.len(), 1, "la copia queda vinculada entre sí");
    assert_ne!(links.into_iter().next().unwrap(), f.clip(v).link_id);

    // Pegar en una pista que ya no existe usa la primera del mismo tipo.
    let ghost = PasteClip { track_id: Uuid::new_v4(), track_kind: TrackKind::Video, offset: 0, clip: f.clip(v) };
    let pasted = f.ok(TimelineOp::PasteClips { clips: vec![ghost], at: 500 }).selection;
    assert_eq!(f.tl.find_clip(pasted[0]).unwrap().0.id, v1);
    assert_eq!(f.clip(pasted[0]).start, 500);
}

#[test]
fn separate_audio_uses_a_free_track_or_creates_one() {
    let mut f = Fx::new();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    f.add(f.audio20, 0, PlaceMode::Overwrite); // A1 ocupada
    let audio = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v] }).selection[0];
    assert_eq!(f.tl.find_clip(audio).unwrap().0.name, "Audio 2");
    // Un vídeo sin audio no se puede separar.
    let silent = f.add(f.video4, 400, PlaceMode::Overwrite);
    assert!(f.run(TimelineOp::SeparateAudio { clip_ids: vec![silent] }).is_err());
    // Borrar el audio separado no devuelve el sonido al vídeo (como en los editores habituales)…
    f.ok(TimelineOp::DeleteClips { clip_ids: vec![audio], ripple: false });
    assert!(f.tl.find_clip(v).is_none(), "estaban vinculados: se borran juntos");
}

#[test]
fn locked_tracks_cannot_be_edited() {
    let mut f = Fx::new();
    let v1 = f.v1();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    f.ok(TimelineOp::UpdateTrack { track_id: v1, name: None, locked: Some(true), hidden: None, muted: None, height: None, volume: None, solo: None });
    assert!(f.run(TimelineOp::DeleteClips { clip_ids: vec![v], ripple: false }).is_err());
    assert!(f.run(TimelineOp::MoveClips { clip_ids: vec![v], delta: 10, track_shift: 0, shift_kind: TrackKind::Video }).is_err());
    // Dividir todo ignora las pistas bloqueadas.
    assert!(f.run(TimelineOp::Split { frame: 50, clip_ids: None }).is_err());
    // Añadir sin pista indicada crea otra pista si la única está bloqueada.
    let n = f.add(f.video4, 0, PlaceMode::Overwrite);
    assert_ne!(f.tl.find_clip(n).unwrap().0.id, v1);
}

#[test]
fn tracks_add_remove_reorder() {
    let mut f = Fx::new();
    f.ok(TimelineOp::AddTrack { kind: TrackKind::Video, index: None });
    f.ok(TimelineOp::AddTrack { kind: TrackKind::Audio, index: None });
    f.ok(TimelineOp::AddTrack { kind: TrackKind::Video, index: Some(0) });
    let names: Vec<_> = f.tl.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["Vídeo 3", "Vídeo 1", "Vídeo 2", "Audio 1", "Audio 2"]);
    let v3 = f.tl.tracks[0].id;
    f.ok(TimelineOp::MoveTrack { track_id: v3, index: 9 });
    assert_eq!(f.tl.tracks[2].name, "Vídeo 3");
    for id in [f.tl.tracks[0].id, f.tl.tracks[1].id] {
        f.ok(TimelineOp::RemoveTrack { track_id: id });
    }
    let last_video = f.tl.tracks_of(TrackKind::Video).next().unwrap().id;
    assert!(f.run(TimelineOp::RemoveTrack { track_id: last_video }).is_err(), "queda una de vídeo");
}

#[test]
fn markers() {
    let mut f = Fx::new();
    f.ok(TimelineOp::AddMarker { frame: 90, name: Some("Cambio de plano".into()), color: Some("#ff0000".into()) });
    f.ok(TimelineOp::AddMarker { frame: -5, name: None, color: Some("rojo".into()) });
    assert_eq!(f.tl.markers[0].frame, 0);
    assert_eq!(f.tl.markers[0].color, "#f2b53d", "color no válido → predeterminado");
    let id = f.tl.markers[1].id;
    f.ok(TimelineOp::UpdateMarker { marker_id: id, frame: Some(10), name: None, color: None });
    assert_eq!(f.tl.markers[1].frame, 10);
    f.ok(TimelineOp::RemoveMarker { marker_id: id });
    assert_eq!(f.tl.markers.len(), 1);
}

#[test]
fn retime_preserves_real_time() {
    let mut f = Fx::new();
    let v = f.add_trimmed(f.video10, 300, 150, 0); // 10 s → 15 s a 30 fps
    f.ok(TimelineOp::AddMarker { frame: 60, name: None, color: None });
    f.tl.retime(TimeBase::new(FPS30), TimeBase::new(Rational::integer(25)), &f.media);
    assert_eq!((f.clip(v).start, f.clip(v).duration), (250, 125));
    assert_eq!(f.tl.markers[0].frame, 50);
    f.tl.validate(&f.media, TimeBase::new(Rational::integer(25))).unwrap();
}

#[test]
fn validation_catches_corruption() {
    let mut f = Fx::new();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    let tb = TimeBase::new(FPS30);
    let mut broken = f.tl.clone();
    broken.find_clip_mut(v).unwrap().duration = 400; // más que los 10 s de material
    assert!(broken.validate(&f.media, tb).is_err());
    let mut overlap = f.tl.clone();
    let mut c = overlap.find_clip(v).unwrap().1.clone();
    c.id = Uuid::new_v4();
    c.start = 100;
    overlap.tracks[0].clips.push(c);
    overlap.normalize();
    assert!(overlap.validate(&f.media, tb).is_err());
}

#[test]
fn ops_roundtrip_through_json_as_the_interface_sends_them() {
    let id = Uuid::new_v4();
    let json = format!(r#"{{"op":"trimClip","clipId":"{id}","edge":"end","frame":120,"ripple":true}}"#);
    let op: TimelineOp = serde_json::from_str(&json).unwrap();
    assert_eq!(op, TimelineOp::TrimClip { clip_id: id, edge: Edge::End, frame: 120, ripple: true });
    let add = r#"{"op":"addClips","items":[{"mediaId":"6a3f1f9e-2f0e-4d43-9f0c-1b2c3d4e5f60"}]}"#;
    assert!(matches!(serde_json::from_str::<TimelineOp>(add).unwrap(), TimelineOp::AddClips { mode: PlaceMode::Overwrite, .. }));
}

#[test]
fn freeze_frame_splits_inserts_a_still_and_ripples() {
    let mut f = Fx::new();
    let v = f.add(f.video10, 0, PlaceMode::Overwrite);
    let after = f.add(f.video4, 300, PlaceMode::Overwrite);
    // Con el audio separado, el audio vinculado también se desplaza.
    let audio = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v] }).selection[0];
    let out = f.ok(TimelineOp::FreezeFrame { clip_id: v, frame: 90, duration: 60 });
    let still = f.clip(out.selection[0]);
    assert!(still.freeze && still.muted);
    assert_eq!((still.start, still.duration, still.source_in_us), (90, 60, 3_000_000));
    // El vídeo se partió en 90 y la segunda parte empieza tras la imagen fija.
    let v1 = f.v1();
    assert_eq!(f.spans(v1), vec![(0, 90, 0), (90, 60, 3000), (150, 210, 3000), (360, 120, 0)]);
    assert_eq!(f.clip(after).start, 360);
    let a = f.spans(f.a1());
    assert_eq!(a, vec![(0, 90, 0), (150, 210, 3000)], "el audio separado se partió y desplazó igual");
    let _ = audio;
    // Un congelado se puede alargar sin límite de material, y partirlo no avanza el origen.
    f.ok(TimelineOp::TrimClip { clip_id: still.id, edge: Edge::End, frame: 400, ripple: true });
    assert_eq!(f.clip(still.id).duration, 310);
    let right = f.ok(TimelineOp::Split { frame: 200, clip_ids: Some(vec![still.id]) }).selection[0];
    assert_eq!(f.clip(right).source_in_us, 3_000_000);
    // Ni velocidad ni congelar un congelado.
    assert!(f.run(TimelineOp::FreezeFrame { clip_id: right, frame: 250, duration: 10 }).is_err());
    assert!(f.run(TimelineOp::SetSpeed { clip_ids: vec![right], speed: 2.0 }).is_err());
}

#[test]
fn keyframes_stay_with_the_content_when_trimming_splitting_and_changing_speed() {
    use super::style::{Ease, Key};
    let mut f = Fx::new();
    let v = f.add_trimmed(f.video4, 0, 60, 0);
    let keys = json!({ "keyframes": { "x": [{ "frame": 0, "value": 0.0, "ease": "linear" }, { "frame": 60, "value": 0.6, "ease": "linear" }] } });
    f.ok(TimelineOp::UpdateLook { clip_ids: vec![v], patch: keys, label: None });
    let at = |f: &Fx, id: Uuid, timeline_frame: Frame| {
        let c = f.clip(id);
        c.look.transform_at((timeline_frame - c.start) as f64).x
    };
    assert!((at(&f, v, 30) - 0.3).abs() < 1e-9);
    // Recortar por delante: el mismo fotograma de la línea de tiempo conserva su valor.
    f.ok(TimelineOp::TrimClip { clip_id: v, edge: Edge::Start, frame: 10, ripple: false });
    assert!((at(&f, v, 30) - 0.3).abs() < 1e-9, "tras recortar: {}", at(&f, v, 30));
    assert_eq!(f.clip(v).look.keyframes.x[0], Key { frame: -10, value: 0.0, ease: Ease::Linear });
    // Dividir: cada parte sigue la misma curva.
    let right = f.ok(TimelineOp::Split { frame: 40, clip_ids: Some(vec![v]) }).selection[0];
    assert!((at(&f, v, 20) - 0.2).abs() < 1e-9);
    assert!((at(&f, right, 50) - 0.5).abs() < 1e-9, "{}", at(&f, right, 50));
    // Doble velocidad: la animación dura la mitad.
    f.ok(TimelineOp::SetSpeed { clip_ids: vec![v], speed: 2.0 });
    let c = f.clip(v);
    assert_eq!(c.look.keyframes.x.iter().map(|k| k.frame).collect::<Vec<_>>(), vec![-5, 25]);
}

// --- Regresiones encontradas en la revisión de la fase 7 ---

/// Dos vídeos seguidos, cada uno con su audio separado (vinculado).
fn two_separated(f: &mut Fx) -> (Uuid, Uuid, Uuid, Uuid) {
    let v1 = f.add_trimmed(f.video10, 50, 100, 2_000_000);
    let v2 = f.add_trimmed(f.video10, 150, 100, 2_000_000);
    let out = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v1, v2] });
    (v1, out.selection[0], v2, out.selection[1])
}

#[test]
fn ripple_extending_a_linked_clip_moves_followers_once() {
    let mut f = Fx::new();
    let (v1, a1, v2, a2) = two_separated(&mut f);
    f.ok(TimelineOp::TrimClip { clip_id: v1, edge: Edge::End, frame: 160, ripple: true });
    assert_eq!((f.clip(v1).end(), f.clip(a1).end()), (160, 160));
    assert_eq!((f.clip(v2).start, f.clip(a2).start), (160, 160), "desplazados 10, no 20");
    let mut f = Fx::new();
    let (v1, _, v2, a2) = two_separated(&mut f);
    f.ok(TimelineOp::TrimClip { clip_id: v1, edge: Edge::Start, frame: 40, ripple: true });
    assert_eq!(f.clip(v1).end(), 160);
    assert_eq!((f.clip(v2).start, f.clip(a2).start), (160, 160));
}

#[test]
fn moving_up_onto_a_new_track_keeps_linked_audio_on_audio_tracks() {
    let mut f = Fx::new();
    let v1 = f.add_trimmed(f.video10, 0, 100, 0);
    let a1 = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v1] }).selection[0];
    f.ok(TimelineOp::MoveClips { clip_ids: vec![v1], delta: 0, track_shift: 1, shift_kind: TrackKind::Video });
    assert_eq!(f.tl.find_clip(a1).unwrap().0.kind, TrackKind::Audio);
    assert_eq!(f.tl.find_clip(v1).unwrap().0.kind, TrackKind::Video);
    // Con un archivo de audio vinculado, también.
    let mut f = Fx::new();
    let v1 = f.add_trimmed(f.video10, 0, 100, 0);
    let a = f.add_trimmed(f.audio20, 0, 100, 0);
    f.ok(TimelineOp::Link { clip_ids: vec![v1, a] });
    f.ok(TimelineOp::MoveClips { clip_ids: vec![v1], delta: 0, track_shift: 1, shift_kind: TrackKind::Video });
    assert_eq!(f.tl.find_clip(a).unwrap().0.kind, TrackKind::Audio);
}

#[test]
fn speed_on_several_adjacent_clips_keeps_them_together() {
    let mut f = Fx::new();
    let c1 = f.add_trimmed(f.video10, 0, 60, 0);
    let c2 = f.add_trimmed(f.video10, 60, 60, 3_000_000);
    let c3 = f.add_trimmed(f.video10, 120, 60, 6_000_000);
    f.ok(TimelineOp::SetSpeed { clip_ids: vec![c1, c2], speed: 2.0 });
    assert_eq!((f.clip(c1).start, f.clip(c1).end()), (0, 30));
    assert_eq!((f.clip(c2).start, f.clip(c2).end()), (30, 60));
    assert_eq!(f.clip(c3).start, 60);
    f.ok(TimelineOp::SetSpeed { clip_ids: vec![c1, c2], speed: 0.5 });
    assert_eq!((f.clip(c1).end(), f.clip(c2).start, f.clip(c2).end(), f.clip(c3).start), (120, 120, 240, 240));
}

#[test]
fn moving_two_clips_keeps_the_transition_between_them() {
    let mut f = Fx::new();
    let c1 = f.add_trimmed(f.video10, 0, 60, 1_000_000);
    let c2 = f.add_trimmed(f.video10, 60, 60, 4_000_000);
    f.ok(TimelineOp::AddTransition { left_clip_id: c1, right_clip_id: c2, kind: style::TransitionKind::Dissolve, frames: 20 });
    f.ok(TimelineOp::MoveClips { clip_ids: vec![c1, c2], delta: 0, track_shift: 1, shift_kind: TrackKind::Video });
    let (t, _) = f.tl.find_clip(c1).unwrap();
    assert_eq!(t.transitions.len(), 1, "la transición viaja con sus clips");
    assert_eq!(f.tl.tracks.iter().map(|t| t.transitions.len()).sum::<usize>(), 1);
}

#[test]
fn insert_keeps_linked_audio_in_sync() {
    let mut f = Fx::new();
    let v1 = f.add_trimmed(f.video10, 0, 100, 0);
    let v2 = f.add_trimmed(f.video10, 100, 100, 0);
    let out = f.ok(TimelineOp::SeparateAudio { clip_ids: vec![v1, v2] });
    let a2 = out.selection[1];
    f.ok(TimelineOp::AddClips {
        items: vec![NewClip { media_id: f.video10, track_id: None, start: Some(100), source_in_us: Some(0), duration: Some(30) }],
        mode: PlaceMode::Insert,
    });
    assert_eq!((f.clip(v2).start, f.clip(a2).start), (130, 130));
    // Insertar en medio de un clip lo parte sin romper su vínculo.
    f.ok(TimelineOp::AddClips {
        items: vec![NewClip { media_id: f.video10, track_id: None, start: Some(50), source_in_us: Some(0), duration: Some(10) }],
        mode: PlaceMode::Insert,
    });
    let a1 = out.selection[0];
    assert_eq!(f.clip(a1).end(), 50);
    let v1_right = f.tl.tracks[0].clips.iter().find(|c| c.start == 60).unwrap().clone();
    assert!(v1_right.link_id.is_some(), "la parte derecha sigue vinculada a su audio");
    f.tl.validate(&f.media, TimeBase::new(FPS30)).unwrap();
}

#[test]
fn retime_keeps_freeze_frames_and_durations() {
    let mut f = Fx::new();
    let v = f.add_trimmed(f.video10, 0, 300, 0);
    let still = f.ok(TimelineOp::FreezeFrame { clip_id: v, frame: 290, duration: 90 }).selection[0];
    f.tl.retime(TimeBase::new(FPS30), TimeBase::new(Rational::integer(25)), &f.media);
    assert_eq!(f.clip(still).duration, 75, "3 s siguen siendo 3 s");
}

#[test]
fn batch_applies_all_or_nothing() {
    let mut f = Fx::new();
    let v = f.add_trimmed(f.video10, 0, 60, 0);
    f.ok(TimelineOp::Batch {
        ops: vec![
            TimelineOp::SetClipProps { clip_ids: vec![v], enabled: None, muted: None, volume: Some(0.5), audio_detached: None, audio_fade_in: None, audio_fade_out: None, eq: None, voice: None },
            TimelineOp::UpdateLook { clip_ids: vec![v], patch: json!({ "opacity": 0.5 }), label: None },
        ],
        label: "Dos cambios".into(),
    });
    assert_eq!((f.clip(v).volume, f.clip(v).look.opacity), (0.5, 0.5));
    // Si una falla, no se aplica ninguna.
    let r = f.run(TimelineOp::Batch {
        ops: vec![
            TimelineOp::SetClipProps { clip_ids: vec![v], enabled: None, muted: None, volume: Some(1.0), audio_detached: None, audio_fade_in: None, audio_fade_out: None, eq: None, voice: None },
            TimelineOp::UpdateLook { clip_ids: vec![v], patch: json!({ "opacity": 7.0 }), label: None },
        ],
        label: "x".into(),
    });
    assert!(r.is_err());
    assert_eq!(f.clip(v).volume, 0.5);
}

#[test]
fn replace_source_swaps_the_medium_without_moving_anything() {
    let mut fx = Fx::new();
    let v = fx.add_trimmed(fx.video10, 30, 60, 1_000_000);
    let swap = |clip, media, source_in_us| TimelineOp::ReplaceSource { items: vec![SourceSwap { clip_id: clip, media_id: media, source_in_us }], label: None };
    // Un vídeo que suena no puede pasar a un medio mudo (se quedaría sin sonido sin avisar).
    assert!(fx.run(swap(v, fx.video4, 0)).is_err());
    // Ni a un sonido, ni a un tramo que no cabe en el medio nuevo.
    assert!(fx.run(swap(v, fx.audio20, 0)).is_err());
    let other = Uuid::new_v4();
    fx.media.insert(other, MediaLimits { kind: MediaKind::Video, duration_us: Some(3_000_000), has_audio: true });
    assert!(fx.run(swap(v, other, 2_000_000)).is_err(), "2 s + 2 s no caben en 3 s");
    fx.ok(swap(v, other, 500_000));
    let c = fx.tl.find_clip(v).unwrap().1;
    assert_eq!((c.media_id(), c.source_in_us, c.start, c.duration), (Some(other), 500_000, 30, 60));
    // Con el sonido separado, sí puede pasar a un medio mudo; con la pista bloqueada, no.
    fx.ok(TimelineOp::SetClipProps { clip_ids: vec![v], enabled: None, muted: None, volume: None, audio_detached: Some(true), audio_fade_in: None, audio_fade_out: None, eq: None, voice: None });
    let v1 = fx.v1();
    fx.ok(TimelineOp::UpdateTrack { track_id: v1, name: None, locked: Some(true), hidden: None, muted: None, height: None, volume: None, solo: None });
    assert!(fx.run(swap(v, fx.video4, 0)).is_err());
    fx.ok(TimelineOp::UpdateTrack { track_id: v1, name: None, locked: Some(false), hidden: None, muted: None, height: None, volume: None, solo: None });
    fx.ok(swap(v, fx.video4, 0));
}

#[test]
fn speed_curves_keep_the_content_in_place_when_editing() {
    use super::speed::{SpeedCurve, SpeedPreset};
    let mut fx = Fx::new();
    let tb = TimeBase::new(FPS30);
    // Margen para alargar con curva (lo mismo comprueba src/lib/speed.test.ts).
    let id = fx.add_trimmed(fx.video10, 0, 90, 400_000);
    let mut probe = fx.tl.find_clip(id).unwrap().1.clone();
    fx.ok(TimelineOp::DeleteClips { clip_ids: vec![id], ripple: false });
    probe.speed_curve = Some(SpeedCurve::new(SpeedPreset::SpeedUp));
    assert_eq!((probe.room_before(tb), probe.room_after(tb, 5_000_000)), (36, 28));
    // La inversa: en qué fotograma se ve cada punto del medio.
    for local in [-10.0, 0.0, 17.25, 60.0, 95.0] {
        let us = probe.source_at(tb, local) - probe.source_in_us as f64;
        assert!((probe.local_at_source(tb, us) - local).abs() < 1e-6, "{local}");
    }
    let v = fx.add_trimmed(fx.video10, 0, 120, 1_000_000);
    fx.ok(TimelineOp::SetSpeedCurve { clip_ids: vec![v], preset: Some(SpeedPreset::Hero) });
    let whole = fx.tl.find_clip(v).unwrap().1.clone();
    // El tramo de medio no cambia (la curva tiene media 1).
    assert_eq!(whole.source_at(tb, 120.0).round() as i64, 1_000_000 + 4_000_000);
    // Al dividir, cada parte sigue mostrando exactamente lo mismo en cada fotograma.
    let right = fx.ok(TimelineOp::Split { frame: 50, clip_ids: Some(vec![v]) }).selection;
    let r = fx.tl.find_clip(right[0]).unwrap().1.clone();
    let l = fx.tl.find_clip(v).unwrap().1.clone();
    for f in [0.0, 13.0, 49.0] {
        assert!((l.source_at(tb, f) - whole.source_at(tb, f)).abs() < 2.0, "izquierda en {f}");
    }
    for f in [50.0, 77.0, 119.0] {
        assert!((r.source_at(tb, f - 50.0) - whole.source_at(tb, f)).abs() < 2.0, "derecha en {f}");
    }
    // Recortar el final de la derecha y volver a alargarlo recupera la misma curva.
    fx.ok(TimelineOp::TrimClip { clip_id: r.id, edge: Edge::End, frame: 100, ripple: false });
    fx.ok(TimelineOp::TrimClip { clip_id: r.id, edge: Edge::End, frame: 120, ripple: false });
    let r2 = fx.tl.find_clip(r.id).unwrap().1;
    assert!((r2.source_at(tb, 69.0) - whole.source_at(tb, 119.0)).abs() < 2.0);
    // Congelar toma el fotograma que se ve con la curva.
    let still = fx.ok(TimelineOp::FreezeFrame { clip_id: l.id, frame: 30, duration: 15 }).selection[0];
    let s = fx.tl.find_clip(still).unwrap().1;
    assert!((s.source_in_us as f64 - whole.source_at(tb, 30.0)).abs() < 2.0 && s.speed_curve.is_none());
    // Una curva que dejaría el clip demasiado rápido no se acepta.
    let fast = fx.add(fx.audio20, 300, PlaceMode::Overwrite);
    fx.ok(TimelineOp::SetSpeed { clip_ids: vec![fast], speed: 16.0 });
    assert!(fx.run(TimelineOp::SetSpeedCurve { clip_ids: vec![fast], preset: Some(SpeedPreset::FlashIn) }).is_err());
    // Quitar la curva deja la velocidad media.
    fx.ok(TimelineOp::SetSpeedCurve { clip_ids: vec![v], preset: None });
    assert!(fx.tl.find_clip(v).unwrap().1.speed_curve.is_none());
}

#[test]
fn overwriting_part_of_a_curved_clip_keeps_the_rest_in_place() {
    use super::speed::SpeedPreset;
    let mut fx = Fx::new();
    let tb = TimeBase::new(FPS30);
    let v = fx.add_trimmed(fx.video10, 0, 120, 1_000_000);
    fx.ok(TimelineOp::SetSpeedCurve { clip_ids: vec![v], preset: Some(SpeedPreset::SlowDown) });
    let whole = fx.tl.find_clip(v).unwrap().1.clone();
    // Un clip encima del final y otro en medio (que lo parte en dos).
    fx.add_trimmed(fx.video10, 80, 60, 0);
    fx.add_trimmed(fx.video10, 40, 20, 0);
    let v1 = fx.v1();
    let track = fx.tl.tracks.iter().find(|t| t.id == v1).unwrap();
    let left = track.clips.iter().find(|c| c.id == v).unwrap();
    let mid = track.clips.iter().find(|c| c.start == 60).unwrap();
    for f in [0.0, 20.0, 39.0] {
        assert!((left.source_at(tb, f) - whole.source_at(tb, f)).abs() < 2.0, "izquierda en {f}");
    }
    for f in [60.0, 70.0, 79.0] {
        assert!((mid.source_at(tb, f - 60.0) - whole.source_at(tb, f)).abs() < 2.0, "centro en {f}");
    }
}

#[test]
fn removing_a_curve_cannot_leave_an_impossible_constant_speed() {
    use super::speed::SpeedPreset;
    let mut fx = Fx::new();
    let v = fx.add(fx.audio20, 0, PlaceMode::Overwrite);
    fx.ok(TimelineOp::SetSpeed { clip_ids: vec![v], speed: 8.0 });
    fx.ok(TimelineOp::SetSpeedCurve { clip_ids: vec![v], preset: Some(SpeedPreset::JumpCut) });
    let d = fx.tl.find_clip(v).unwrap().1.duration;
    // El trozo central del salto va mucho más rápido que la media.
    fx.ok(TimelineOp::Split { frame: d * 47 / 100, clip_ids: None });
    fx.ok(TimelineOp::Split { frame: d * 53 / 100, clip_ids: None });
    let mid = fx.tl.tracks.iter().flat_map(|t| t.clips.iter()).find(|c| c.start == d * 47 / 100).unwrap().clone();
    assert!(mid.speed > 16.0, "{}", mid.speed);
    let e = fx.run(TimelineOp::SetSpeedCurve { clip_ids: vec![mid.id], preset: None }).unwrap_err().to_string();
    assert!(e.contains("Sin la curva"), "{e}");
    // Una ventana desbordada (proyecto manipulado) no pasa la validación.
    let c = fx.tl.find_clip_mut(mid.id).unwrap();
    c.speed_curve = Some(super::speed::SpeedCurve { preset: SpeedPreset::Hero, from: -1.7e308, to: 1.7e308 });
    assert!(fx.tl.validate(&fx.media, TimeBase::new(FPS30)).is_err());
}
