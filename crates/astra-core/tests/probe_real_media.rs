//! Análisis y generación de recursos con medios reales.

mod common;

use astra_core::cancel::CancelToken;
use astra_core::ffmpeg::EncoderCatalog;
use astra_core::media::assets::{self, CacheDirs, Waveform};
use astra_core::media::probe::probe;
use astra_core::media::{support, Fingerprint, MediaKind, PreviewSupport};
use astra_core::{AstraError, Rational};
use common::{fixtures, tools};
use std::path::Path;
use std::time::{Duration, Instant};

fn source<'a>(path: &'a Path, r: &'a astra_core::media::probe::ProbeResult, fp: &'a Fingerprint) -> assets::AssetSource<'a> {
    assets::AssetSource { path, kind: r.kind, info: &r.info, fingerprint: fp }
}

#[test]
fn probes_every_format_correctly() {
    let t = tools();
    let f = fixtures();
    let c = CancelToken::new();

    let h264 = probe(&t, &f.path("h264_720p30.mp4"), &c).unwrap();
    assert_eq!(h264.kind, MediaKind::Video);
    let v = h264.info.video.as_ref().unwrap();
    assert_eq!((v.codec.as_str(), v.width, v.height), ("h264", 1280, 720));
    assert_eq!(v.frame_rate, Some(Rational::integer(30)));
    assert!(!v.variable_frame_rate, "frecuencia constante");
    assert!((h264.info.duration.unwrap() - 3.0).abs() < 0.15);
    assert_eq!(h264.info.audio.as_ref().unwrap().codec, "aac");
    assert_eq!(support::classify(h264.kind, &h264.info, &f.path("h264_720p30.mp4")), PreviewSupport::Native);

    let webm = probe(&t, &f.path("vp9_360p25.webm"), &c).unwrap();
    assert_eq!(webm.info.video.as_ref().unwrap().codec, "vp9");
    assert_eq!(webm.info.audio.as_ref().unwrap().codec, "opus");
    assert_eq!(support::classify(webm.kind, &webm.info, &f.path("vp9_360p25.webm")), PreviewSupport::Native);

    let prores = probe(&t, &f.path("prores_ntsc.mov"), &c).unwrap();
    let pv = prores.info.video.as_ref().unwrap();
    assert_eq!(pv.codec, "prores");
    assert_eq!(pv.frame_rate, Rational::new(30000, 1001), "29,97 exacto");
    assert_eq!(pv.bit_depth, Some(10));
    assert_eq!(support::classify(prores.kind, &prores.info, &f.path("prores_ntsc.mov")), PreviewSupport::NeedsProxy);

    let rotated = probe(&t, &f.path("rotated.mp4"), &c).unwrap();
    let rv = rotated.info.video.as_ref().unwrap();
    assert!(rv.rotation == 90 || rv.rotation == 270, "rotación detectada: {}", rv.rotation);
    assert_eq!(rv.display_size(), (720, 1280));

    let wav = probe(&t, &f.path("tone_48k.wav"), &c).unwrap();
    assert_eq!(wav.kind, MediaKind::Audio);
    assert_eq!(wav.info.audio.as_ref().unwrap().sample_rate, Some(48_000));
    assert!(probe(&t, &f.path("tone.mp3"), &c).unwrap().kind == MediaKind::Audio);
    assert!(probe(&t, &f.path("tone.flac"), &c).unwrap().kind == MediaKind::Audio);

    let png = probe(&t, &f.path("still.png"), &c).unwrap();
    assert_eq!(png.kind, MediaKind::Image);
    assert_eq!(png.info.duration, None);
    assert_eq!(png.info.video.as_ref().unwrap().width, 800);
}

#[test]
fn detects_variable_frame_rate() {
    let r = probe(&tools(), &fixtures().path("vfr_phone.mp4"), &CancelToken::new()).unwrap();
    assert!(r.info.video.unwrap().variable_frame_rate);
}

#[test]
fn broken_files_give_understandable_errors() {
    let t = tools();
    for name in common::BROKEN_MEDIA {
        let err = probe(&t, &fixtures().path(name), &CancelToken::new()).unwrap_err();
        assert!(
            matches!(err, AstraError::UnsupportedMedia(_)),
            "{name} debería ser UnsupportedMedia, fue {err:?}"
        );
        assert!(!err.to_string().is_empty());
    }
    let missing = probe(&t, &fixtures().path("no-existe.mp4"), &CancelToken::new()).unwrap_err();
    assert_eq!(missing.code(), "not_found");
}

#[test]
fn thumbnail_is_a_real_jpeg_of_the_right_size() {
    let t = tools();
    let f = fixtures();
    let dir = tempfile::tempdir().unwrap();
    let src = f.path("h264_720p30.mp4");
    let r = probe(&t, &src, &CancelToken::new()).unwrap();
    let dest = dir.path().join("thumb.jpg");
    assets::generate_thumbnail(&t, &src, r.kind, &r.info, &dest, &CancelToken::new()).unwrap();
    let thumb = probe(&t, &dest, &CancelToken::new()).unwrap();
    let tv = thumb.info.video.unwrap();
    assert_eq!(tv.codec, "mjpeg");
    assert_eq!((tv.width, tv.height), (480, 270));
    // No quedan temporales en la carpeta.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn waveform_matches_the_audio() {
    let t = tools();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("w.awf");
    let mut reports = 0;
    let wf = assets::generate_waveform(&t, &fixtures().path("tone_48k.wav"), Some(2.0), &dest, &CancelToken::new(), |_| reports += 1).unwrap();
    // 2 s × 100 picos/s.
    assert!((wf.peaks.len() as i64 - 200).abs() <= 2, "picos: {}", wf.peaks.len());
    // Seno a volumen 0,5 → picos en torno a ±64 (escala −128…127).
    let max = wf.peaks.iter().map(|(_, hi)| *hi).max().unwrap();
    let min = wf.peaks.iter().map(|(lo, _)| *lo).min().unwrap();
    assert!((55..=72).contains(&max), "máximo {max}");
    assert!((-72..=-55).contains(&min), "mínimo {min}");
    assert!(reports > 0, "informa de progreso");
    assert_eq!(Waveform::from_bytes(&std::fs::read(&dest).unwrap()).unwrap(), wf);
}

#[test]
fn proxy_is_playable_h264_and_respects_rotation() {
    let t = tools();
    let catalog = EncoderCatalog::detect(&t);
    let encoder = catalog.proxy.clone().expect("hay codificador de proxies");
    let cache = tempfile::tempdir().unwrap();
    let dirs = CacheDirs::new(cache.path());

    for (name, expected) in [("prores_ntsc.mov", (640, 360)), ("rotated.mp4", (406, 720))] {
        let src = fixtures().path(name);
        let r = probe(&t, &src, &CancelToken::new()).unwrap();
        let fp = Fingerprint::compute(&src).unwrap();
        let mut last = 0.0;
        let out = assets::generate_proxy(&t, Some(&encoder), source(&src, &r, &fp), &dirs.proxies(), &CancelToken::new(), |p| last = p).unwrap();
        assert_eq!(dirs.existing_proxy(&fp), Some(out.clone()));
        let p = probe(&t, &out, &CancelToken::new()).unwrap();
        let pv = p.info.video.as_ref().unwrap();
        let (w, h) = pv.display_size();
        assert!((w as i32 - expected.0).abs() <= 2 && h as i32 == expected.1, "{name}: proxy {w}x{h}");
        assert_eq!(pv.pixel_format.as_deref(), Some("yuv420p"));
        assert_eq!(support::classify(p.kind, &p.info, &out), PreviewSupport::Native, "{name}: el proxy debe reproducirse siempre");
        assert!((p.info.duration.unwrap() - r.info.duration.unwrap()).abs() < 0.2);
        assert!(last > 0.5, "{name}: progreso real informado ({last})");
    }
}

#[test]
fn proxy_generation_can_be_cancelled_without_leftovers() {
    let t = tools();
    let catalog = EncoderCatalog::detect(&t);
    let cache = tempfile::tempdir().unwrap();
    let dirs = CacheDirs::new(cache.path());
    let src = fixtures().path("prores_ntsc.mov");
    let r = probe(&t, &src, &CancelToken::new()).unwrap();
    let fp = Fingerprint::compute(&src).unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let started = Instant::now();
    let err = assets::generate_proxy(&t, catalog.proxy.as_ref(), source(&src, &r, &fp), &dirs.proxies(), &cancel, |_| {}).unwrap_err();
    assert!(matches!(err, AstraError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(dirs.existing_proxy(&fp), None);
    assert_eq!(std::fs::read_dir(dirs.proxies()).unwrap().count(), 0, "sin archivos parciales");
}

#[test]
fn filmstrip_is_one_image_with_evenly_spread_frames() {
    let t = tools();
    let dir = tempfile::tempdir().unwrap();
    let src = fixtures().path("h264_720p30.mp4");
    let r = probe(&t, &src, &CancelToken::new()).unwrap();
    let dest = dir.path().join("strip.jpg");
    let tiles = assets::generate_filmstrip(&t, &src, &r.info, &dest, &CancelToken::new()).unwrap();
    assert_eq!(tiles, 4, "3 s de vídeo: el mínimo de 4 fotogramas");
    let strip = probe(&t, &dest, &CancelToken::new()).unwrap().info.video.unwrap();
    assert_eq!(strip.height, assets::FILMSTRIP_TILE_HEIGHT);
    assert_eq!(strip.width, 128 * tiles, "fotogramas de 128×72 (16:9)");
}
