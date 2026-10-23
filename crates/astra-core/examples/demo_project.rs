//! Crea un proyecto de Astra a partir de archivos multimedia, sin interfaz.
//! Útil para preparar proyectos de prueba y para las pruebas de la interfaz.
//!
//! Uso:
//!   cargo run -p astra-core --example demo_project -- <proyecto.astra> <archivo|carpeta>...
//!     [--cache <carpeta>]      conserva miniaturas, formas de onda y proxies en esa carpeta
//!     [--snapshot <archivo>]   espera a generar todos los recursos y guarda la instantánea en JSON

use astra_core::events::NullSink;
use astra_core::jobs::{JobKind, JobState};
use astra_core::project::ProjectSettings;
use astra_core::{AppPaths, Editor};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let mut positional: Vec<PathBuf> = Vec::new();
    let mut cache: Option<PathBuf> = None;
    let mut snapshot: Option<PathBuf> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--cache") => cache = args.next().map(PathBuf::from),
            Some("--snapshot") => snapshot = args.next().map(PathBuf::from),
            _ => positional.push(PathBuf::from(a)),
        }
    }
    let Some((out, inputs)) = positional.split_first() else {
        eprintln!("Uso: demo_project <proyecto.astra> <archivo|carpeta>... [--cache <carpeta>] [--snapshot <archivo>]");
        std::process::exit(2);
    };

    let tmp = std::env::temp_dir().join(format!("astra-demo-{}", std::process::id()));
    let editor = Editor::new(
        AppPaths {
            config_dir: tmp.join("config"),
            data_dir: tmp.join("data"),
            cache_dir: cache.clone().unwrap_or_else(|| tmp.join("cache")),
            ffmpeg_search_dirs: vec![],
        },
        Arc::new(NullSink),
    );
    let name = out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    editor.new_project(&name, ProjectSettings::default()).expect("crear proyecto");
    editor.import(inputs.to_vec(), None).expect("importar");

    let active = |kind: Option<JobKind>| {
        editor
            .jobs()
            .iter()
            .any(|j| kind.is_none_or(|k| j.kind == k) && matches!(j.state, JobState::Queued | JobState::Running))
    };
    while active(Some(JobKind::Import)) {
        std::thread::sleep(Duration::from_millis(50));
    }
    if snapshot.is_some() {
        // Miniaturas, formas de onda y proxies incluidos.
        while active(None) {
            std::thread::sleep(Duration::from_millis(100));
        }
    } else {
        editor.job_manager().cancel_all();
    }

    let snap = editor.save_project_as(out).expect("guardar");
    println!("{} medios guardados en {}", snap.project.media.len(), snap.path.as_ref().unwrap().display());
    if let Some(path) = snapshot {
        std::fs::write(&path, serde_json::to_vec_pretty(&snap).expect("serializar")).expect("escribir instantánea");
        println!("Instantánea en {}", path.display());
    }
    editor.shutdown();
    let _ = std::fs::remove_dir_all(tmp);
}
