//! Exporta un proyecto `.astra` desde la línea de órdenes (útil para medir el
//! rendimiento del render y para automatizar).
//!
//! Uso: cargo run --release -p astra-core --example export_project -- <proyecto.astra> <salida> [ancho alto] [--hardware] [--add-all]
//!
//! `--add-all` coloca todos los medios del proyecto seguidos en la línea de tiempo antes de exportar.

use astra_core::events::NullSink;
use astra_core::jobs::JobState;
use astra_core::render::presets::{ExportFormat, Quality};
use astra_core::render::ExportSettings;
use astra_core::{AppPaths, Editor};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hardware = args.iter().any(|a| a == "--hardware");
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let (Some(project), Some(out)) = (pos.first(), pos.get(1)) else {
        eprintln!("Uso: export_project <proyecto.astra> <salida> [ancho alto] [--hardware]");
        std::process::exit(2);
    };
    let out = std::path::absolute(PathBuf::from(out.as_str())).expect("ruta");
    let format = match out.extension().and_then(|e| e.to_str()).unwrap_or("mp4") {
        "webm" => ExportFormat::WebmVp9,
        "mov" => ExportFormat::MovProres,
        "wav" => ExportFormat::Wav,
        "mp3" => ExportFormat::Mp3,
        "m4a" => ExportFormat::M4a,
        _ => ExportFormat::Mp4H264,
    };
    let tmp = std::env::temp_dir().join(format!("astra-export-{}", std::process::id()));
    let editor = Editor::new(
        AppPaths { config_dir: tmp.join("c"), data_dir: tmp.join("d"), cache_dir: tmp.join("k"), ffmpeg_search_dirs: vec![] },
        Arc::new(NullSink),
    );
    let mut snap = editor.open_project(&PathBuf::from(project.as_str())).expect("abrir").snapshot;
    if args.iter().any(|a| a == "--add-all") {
        use astra_core::timeline::ops::{NewClip, PlaceMode, TimelineOp};
        for m in snap.project.media.clone() {
            let item = NewClip { media_id: m.id, track_id: None, start: None, source_in_us: None, duration: None };
            snap = editor.timeline_edit(TimelineOp::AddClips { items: vec![item], mode: PlaceMode::Overwrite }).expect("añadir").snapshot;
        }
    }
    let s = &snap.project.settings;
    let (width, height) = match (pos.get(2), pos.get(3)) {
        (Some(w), Some(h)) => (w.parse().unwrap(), h.parse().unwrap()),
        _ => (s.width, s.height),
    };
    let settings = ExportSettings { path: out, format, width, height, quality: Quality::Balanced, encoder: None, hardware, range: None };
    let t = Instant::now();
    let started = editor.export(settings).expect("exportar");
    editor.job_manager().wait_idle(Duration::from_secs(3600));
    let info = editor.job_manager().info(started.job_id).unwrap();
    let secs = t.elapsed().as_secs_f64();
    let frames = snap.project.timeline.duration();
    println!("{:?} en {secs:.1} s ({:.1} fps) → {}", info.state, frames as f64 / secs, started.path.display());
    if info.state != JobState::Succeeded {
        eprintln!("{:?}", info.message);
        std::process::exit(1);
    }
    editor.shutdown();
    let _ = std::fs::remove_dir_all(tmp);
}
