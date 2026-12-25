//! Flujos completos del editor con medios reales: importar, guardar, reabrir,
//! medios ausentes, recuperación, cancelación y recopilación.

mod common;

use astra_core::editor::UNTITLED_NAME;
use astra_core::events::JobEvent;
use astra_core::jobs::JobState;
use astra_core::media::{Fingerprint, MediaKind, PreviewSupport};
use astra_core::project::ProjectSettings;
use astra_core::{AppPaths, AstraError, Editor};
use common::{copy_fixtures, TestEnv, BROKEN_MEDIA, VALID_MEDIA};
use std::sync::Arc;
use std::time::Duration;

fn import_and_wait(env: &TestEnv, paths: Vec<std::path::PathBuf>) {
    let job = env.editor.import(paths, None).unwrap();
    env.wait();
    assert_eq!(env.editor.job_manager().info(job).unwrap().state, JobState::Succeeded);
}

#[test]
fn import_generates_assets_and_reports_broken_files() {
    let env = TestEnv::new();
    env.editor.new_project("Prueba", ProjectSettings::default()).unwrap();
    let media_dir = env.workdir("media");
    copy_fixtures(VALID_MEDIA, &media_dir);
    copy_fixtures(BROKEN_MEDIA, &media_dir);
    std::fs::write(media_dir.join("notas.txt"), "no es un medio").unwrap();

    // Importar la carpeta completa: los .txt se ignoran, los dañados se informan.
    import_and_wait(&env, vec![media_dir.clone()]);

    let snap = env.editor.snapshot().unwrap();
    assert_eq!(snap.project.media.len(), VALID_MEDIA.len());
    assert!(snap.dirty);
    assert_eq!(snap.undo_label.as_deref(), Some("Importar medios"));
    let titles = env.sink.notice_titles();
    assert!(titles.iter().any(|t| t.contains("No se pudieron importar 3")), "avisos: {titles:?}");

    for m in &snap.project.media {
        let rt = &snap.media_runtime[&m.id];
        assert!(rt.online, "{}", m.name);
        if m.kind != MediaKind::Audio {
            assert!(rt.thumbnail.as_ref().is_some_and(|p| p.is_file()), "miniatura de {}", m.name);
        }
        if m.info.audio.is_some() {
            assert!(rt.waveform.as_ref().is_some_and(|p| p.is_file()), "forma de onda de {}", m.name);
        }
    }
    // El ProRes no se reproduce en WebView2: se generó su proxy automáticamente.
    let prores = snap.project.media.iter().find(|m| m.name == "prores_ntsc.mov").unwrap();
    let rt = &snap.media_runtime[&prores.id];
    assert_eq!(rt.preview, PreviewSupport::NeedsProxy);
    assert!(rt.proxy.as_ref().is_some_and(|p| p.is_file()), "proxy automático");

    // La forma de onda se puede leer como bytes para la interfaz.
    let wav = snap.project.media.iter().find(|m| m.name == "tone_48k.wav").unwrap();
    assert!(env.editor.waveform_bytes(wav.id).unwrap().starts_with(b"AWF1"));

    // Importar de nuevo: todo son duplicados.
    import_and_wait(&env, vec![media_dir.join("h264_720p30.mp4")]);
    assert_eq!(env.editor.snapshot().unwrap().project.media.len(), VALID_MEDIA.len());
    assert!(env.sink.notice_titles().iter().any(|t| t.contains("ya estaban")));

    // Toda la importación se deshace en un solo paso, y se rehace igual.
    let undone = env.editor.undo().unwrap();
    assert!(undone.project.media.is_empty());
    let redone = env.editor.redo().unwrap();
    assert_eq!(redone.project.media.len(), VALID_MEDIA.len());

    // Los originales no se han modificado.
    for name in VALID_MEDIA {
        assert_eq!(
            Fingerprint::compute(&media_dir.join(name)).unwrap(),
            Fingerprint::compute(&common::fixtures().path(name)).unwrap()
        );
    }
}

#[test]
fn save_reopen_roundtrip_and_library_organisation() {
    let env = TestEnv::new();
    env.editor.new_project("", ProjectSettings::default()).unwrap();
    assert_eq!(env.editor.snapshot().unwrap().project.name, UNTITLED_NAME);
    let media = copy_fixtures(&["h264_720p30.mp4", "tone.mp3", "still.png"], &env.workdir("media"));
    import_and_wait(&env, media);

    let ids: Vec<_> = env.editor.snapshot().unwrap().project.media.iter().map(|m| m.id).collect();
    let (bin, _) = env.editor.create_bin("Planos", None).unwrap();
    let (sub, _) = env.editor.create_bin("Exteriores", Some(bin)).unwrap();
    env.editor.move_media_to_bin(&ids[..1], Some(sub)).unwrap();
    env.editor.set_favorite(&ids[1..2], true).unwrap();
    env.editor.rename_media(ids[2], "Logotipo").unwrap();
    let (coll, _) = env.editor.create_collection("Para el vídeo", &ids).unwrap();
    env.editor.remove_from_collection(coll, &ids[2..]).unwrap();
    assert!(matches!(env.editor.move_bin(bin, Some(sub)), Err(AstraError::InvalidInput(_))), "sin ciclos");

    // Guardar sin ruta exige elegir una.
    assert!(matches!(env.editor.save_project(), Err(AstraError::ProjectNotSaved)));
    let file = env.workdir("proyectos").join("Mi viaje");
    let saved = env.editor.save_project_as(&file).unwrap();
    let path = saved.path.clone().unwrap();
    assert_eq!(path.extension().unwrap(), "astra");
    assert_eq!(saved.project.name, "Mi viaje", "el proyecto sin título toma el nombre del archivo");
    assert!(!saved.dirty);

    // Cerrar con cambios sin guardar exige confirmación.
    env.editor.rename_project("Mi viaje 2026").unwrap();
    assert!(matches!(env.editor.close_project(false), Err(AstraError::UnsavedChanges)));
    assert!(matches!(env.editor.new_project("x", ProjectSettings::default()), Err(AstraError::UnsavedChanges)));
    env.editor.save_project().unwrap();
    let before = env.editor.snapshot().unwrap().project;
    env.editor.close_project(false).unwrap();
    assert!(!env.editor.has_project());

    let report = env.editor.open_project(&path).unwrap();
    assert!(report.missing.is_empty());
    let after = report.snapshot.project;
    assert_eq!(after, before);
    assert_eq!(after.media.iter().find(|m| m.id == ids[0]).unwrap().bin_id, Some(sub));
    assert!(after.media.iter().find(|m| m.id == ids[1]).unwrap().favorite);
    assert_eq!(after.collections[0].media_ids, ids[..2].to_vec());
    assert_eq!(env.editor.recent_projects()[0].path, path);

    // Eliminar una carpeta conserva su contenido en la carpeta superior.
    env.editor.delete_bin(sub).unwrap();
    let s = env.editor.snapshot().unwrap();
    assert_eq!(s.project.media.iter().find(|m| m.id == ids[0]).unwrap().bin_id, Some(bin));

    // Duplicar crea un proyecto independiente y no cambia el abierto.
    let copy = env.editor.duplicate_project(&env.workdir("proyectos").join("Copia")).unwrap();
    let copy_project = astra_core::project::format::load(&copy).unwrap();
    assert_ne!(copy_project.id, after.id);
    assert_eq!(copy_project.name, "Copia");
    assert_eq!(env.editor.snapshot().unwrap().path, Some(path));
}

#[test]
fn missing_media_is_reported_and_relinked() {
    let env = TestEnv::new();
    env.editor.new_project("Ausentes", ProjectSettings::default()).unwrap();
    let original_dir = env.workdir("originales");
    let media = copy_fixtures(&["h264_720p30.mp4", "tone_48k.wav"], &original_dir);
    import_and_wait(&env, media.clone());
    let project_file = env.workdir("proyecto").join("p.astra");
    env.editor.save_project_as(&project_file).unwrap();
    env.editor.close_project(false).unwrap();

    // El usuario mueve los archivos a otra carpeta.
    let moved_dir = env.workdir("movidos/sub");
    for m in &media {
        std::fs::rename(m, moved_dir.join(m.file_name().unwrap())).unwrap();
    }

    let report = env.editor.open_project(&project_file).unwrap();
    assert_eq!(report.missing.len(), 2, "se avisa, no se eliminan");
    assert_eq!(report.snapshot.project.media.len(), 2);
    assert!(report.snapshot.media_runtime.values().all(|r| !r.online));

    // Reubicar uno a mano con un archivo distinto: pide confirmación.
    let video_id = report.snapshot.project.media.iter().find(|m| m.kind == MediaKind::Video).unwrap().id;
    let other = copy_fixtures(&["vp9_360p25.webm"], &env.workdir("otro"))[0].clone();
    assert!(matches!(env.editor.relink_media(video_id, &other, false), Err(AstraError::FingerprintMismatch)));

    // Buscar en la carpeta los encuentra todos por nombre, tamaño y huella.
    env.editor.search_missing_in_folder(env.root.path().join("movidos")).unwrap();
    env.wait();
    let s = env.editor.snapshot().unwrap();
    assert!(s.media_runtime.values().all(|r| r.online));
    assert!(s.dirty);

    // Forzar un archivo distinto vuelve a analizarlo.
    let forced = env.editor.relink_media(video_id, &other, true).unwrap();
    let v = forced.project.media.iter().find(|m| m.id == video_id).unwrap();
    assert_eq!(v.info.video.as_ref().unwrap().codec, "vp9");
}

#[test]
fn moving_the_whole_project_folder_relocates_media_automatically() {
    let env = TestEnv::new();
    let folder = env.workdir("Viaje");
    let media = copy_fixtures(&["h264_720p30.mp4"], &folder.join("Medios"));
    env.editor.new_project("Viaje", ProjectSettings::default()).unwrap();
    import_and_wait(&env, media);
    env.editor.save_project_as(&folder.join("Viaje.astra")).unwrap();
    env.editor.close_project(false).unwrap();

    let new_folder = env.root.path().join("Disco externo").join("Viaje");
    std::fs::create_dir_all(new_folder.parent().unwrap()).unwrap();
    std::fs::rename(&folder, &new_folder).unwrap();

    let report = env.editor.open_project(&new_folder.join("Viaje.astra")).unwrap();
    assert!(report.missing.is_empty());
    assert_eq!(report.relocated.len(), 1);
    assert!(report.snapshot.project.media[0].path.starts_with(&new_folder));
    assert!(report.snapshot.dirty, "la nueva ruta queda pendiente de guardar");
}

#[test]
fn crash_recovery_restores_unsaved_work() {
    let env = TestEnv::new();
    env.editor.new_project("Sin guardar", ProjectSettings::default()).unwrap();
    env.editor.create_bin("Trabajo importante", None).unwrap();
    assert!(env.editor.autosave_if_needed(0).unwrap().is_some());
    assert!(env.editor.autosave_if_needed(env.editor.snapshot().unwrap().revision).unwrap().is_none(), "sin cambios, no reescribe");

    // "Cierre inesperado": se abandona el editor sin cerrar el proyecto.
    let restarted = env.restart();
    let offers = restarted.recoveries();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].project_name, "Sin guardar");

    let report = restarted.recover(offers[0].project_id).unwrap();
    assert!(report.snapshot.dirty);
    assert_eq!(report.snapshot.project.bins[0].name, "Trabajo importante");

    // Al guardar, la copia de recuperación desaparece.
    restarted.save_project_as(&env.workdir("p").join("recuperado.astra")).unwrap();
    assert!(env.restart().recoveries().is_empty());
}

#[test]
fn import_can_be_cancelled_and_keeps_project_consistent() {
    let env = TestEnv::new();
    env.editor.new_project("Cancelar", ProjectSettings::default()).unwrap();
    let dir = env.workdir("muchos");
    let src = common::fixtures().path("h264_720p30.mp4");
    // 40 archivos distintos (se añade un byte para que no sean duplicados).
    let mut paths = Vec::new();
    for i in 0..40 {
        let p = dir.join(format!("clip_{i:02}.mp4"));
        let mut bytes = std::fs::read(&src).unwrap();
        bytes.extend_from_slice(&[i as u8]);
        std::fs::write(&p, bytes).unwrap();
        paths.push(p);
    }
    let job = env.editor.import(paths, None).unwrap();
    // Espera a que se importe al menos uno y cancela.
    for _ in 0..500 {
        if !env.editor.snapshot().unwrap().project.media.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(env.editor.cancel_job(job));
    env.wait();
    assert_eq!(env.editor.job_manager().info(job).unwrap().state, JobState::Cancelled);
    let count = env.editor.snapshot().unwrap().project.media.len();
    assert!((1..40).contains(&count), "importados antes de cancelar: {count}");
    // Lo importado se deshace en un paso.
    assert!(env.editor.undo().unwrap().project.media.is_empty());
    assert!(env
        .sink
        .jobs
        .lock()
        .iter()
        .any(|e| matches!(e, JobEvent::Finished { id, .. } if *id == job)));
}

#[test]
fn collect_media_copies_originals_next_to_the_project() {
    let env = TestEnv::new();
    let scattered = env.workdir("Descargas");
    let media = copy_fixtures(&["h264_720p30.mp4", "tone.flac"], &scattered);
    env.editor.new_project("Entrega", ProjectSettings::default()).unwrap();
    import_and_wait(&env, media.clone());
    assert!(matches!(env.editor.collect_media(None), Err(AstraError::ProjectNotSaved)));

    let project_dir = env.workdir("Entrega");
    env.editor.save_project_as(&project_dir.join("Entrega.astra")).unwrap();
    env.editor.collect_media(None).unwrap();
    env.wait();

    let snap = env.editor.snapshot().unwrap();
    let collected = project_dir.join("Entrega - Medios");
    for m in &snap.project.media {
        assert!(m.path.starts_with(&collected), "{} → {}", m.name, m.path.display());
        assert_eq!(Fingerprint::compute(&m.path).unwrap(), m.fingerprint);
    }
    // Los originales siguen intactos en su sitio.
    for p in &media {
        assert!(p.is_file());
    }
    // Recopilar dos veces no duplica archivos.
    env.editor.collect_media(None).unwrap();
    env.wait();
    assert_eq!(std::fs::read_dir(&collected).unwrap().count(), 2);
}

#[test]
fn works_without_ffmpeg_and_explains_why_import_fails() {
    let root = tempfile::tempdir().unwrap();
    let paths = AppPaths {
        config_dir: root.path().join("c"),
        data_dir: root.path().join("d"),
        cache_dir: root.path().join("k"),
        ffmpeg_search_dirs: vec![],
    };
    let editor = Editor::with_tools(paths, Arc::new(astra_core::events::NullSink), None, Some("FFmpeg ausente".into()));
    assert!(editor.capabilities().ffmpeg_version.is_none());
    editor.new_project("Sin FFmpeg", ProjectSettings::default()).unwrap();
    let err = editor.import(vec![root.path().join("x.mp4")], None).unwrap_err();
    assert_eq!(err.code(), "ffmpeg_missing");
    // La gestión del proyecto sigue funcionando.
    editor.create_bin("Carpeta", None).unwrap();
    editor.save_project_as(&root.path().join("p.astra")).unwrap();
}

#[test]
fn rejects_invalid_project_settings() {
    let env = TestEnv::new();
    let odd_width = ProjectSettings { width: 1919, ..ProjectSettings::default() };
    assert_eq!(env.editor.new_project("x", odd_width).unwrap_err().code(), "invalid_input");
    env.editor.new_project("x", ProjectSettings::default()).unwrap();
    let bad_rate = ProjectSettings { sample_rate: 12345, ..ProjectSettings::default() };
    assert!(env.editor.update_project_settings(bad_rate).is_err());
    assert!(!env.editor.snapshot().unwrap().dirty, "un cambio rechazado no ensucia el proyecto");
}

#[test]
fn timeline_edits_are_undoable_saved_and_follow_media_changes() {
    use astra_core::timeline::ops::{NewClip, PlaceMode, TimelineOp};
    use astra_core::Rational;

    let env = TestEnv::new();
    env.editor.new_project("Montaje", ProjectSettings::default()).unwrap();
    let media = copy_fixtures(&["h264_720p30.mp4", "tone_48k.wav"], &env.workdir("media"));
    import_and_wait(&env, media);
    let snap = env.editor.snapshot().unwrap();
    let video = snap.project.media.iter().find(|m| m.kind == MediaKind::Video).unwrap().id;
    let audio = snap.project.media.iter().find(|m| m.kind == MediaKind::Audio).unwrap().id;

    let add = |media_id, start| TimelineOp::AddClips {
        items: vec![NewClip { media_id, track_id: None, start: Some(start), source_in_us: None, duration: None }],
        mode: PlaceMode::Overwrite,
    };
    let r = env.editor.timeline_edit(add(video, 0)).unwrap();
    let clip = r.outcome.selection[0];
    assert_eq!(r.snapshot.undo_label.as_deref(), Some("Añadir clip"));
    env.editor.timeline_edit(add(audio, 0)).unwrap();
    let split = env.editor.timeline_edit(TimelineOp::Split { frame: 45, clip_ids: Some(vec![clip]) }).unwrap();
    assert_eq!(split.snapshot.undo_label.as_deref(), Some("Dividir"));
    assert_eq!(split.snapshot.project.timeline.duration(), 90, "3 s a 30 fps");

    // Una operación inválida no cambia nada.
    let before = env.editor.snapshot().unwrap().project.timeline;
    assert!(env.editor.timeline_edit(TimelineOp::Split { frame: 9999, clip_ids: None }).is_err());
    assert_eq!(env.editor.snapshot().unwrap().project.timeline, before);

    // Deshacer devuelve el clip entero.
    let undone = env.editor.undo().unwrap();
    assert_eq!(undone.project.timeline.tracks[0].clips.len(), 1);
    env.editor.redo().unwrap();

    // Guardar y reabrir conserva la línea de tiempo.
    let path = env.workdir("p").join("montaje.astra");
    env.editor.save_project_as(&path).unwrap();
    let saved = env.editor.snapshot().unwrap().project.timeline;
    env.editor.close_project(false).unwrap();
    let reopened = env.editor.open_project(&path).unwrap().snapshot.project.timeline;
    assert_eq!(reopened, saved);

    // Cambiar a 25 fps conserva el tiempo real de los clips.
    let s = ProjectSettings { frame_rate: Rational::integer(25), ..ProjectSettings::default() };
    let retimed = env.editor.update_project_settings(s).unwrap();
    assert_eq!(retimed.project.timeline.duration(), 75, "3 s a 25 fps");

    // Quitar un medio de la biblioteca quita sus clips (y se puede deshacer).
    let after = env.editor.remove_media(&[video]).unwrap();
    assert!(after.project.timeline.clips().all(|c| c.media_id() != Some(video)));
    let restored = env.editor.undo().unwrap();
    assert!(restored.project.timeline.clips().any(|c| c.media_id() == Some(video)));
}

#[test]
fn luts_travel_with_the_project() {
    let env = TestEnv::new();
    let folder = env.workdir("Corto");
    let cube = folder.join("LUTs").join("Cálido.cube");
    std::fs::create_dir_all(cube.parent().unwrap()).unwrap();
    std::fs::write(&cube, "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();
    env.editor.new_project("Corto", ProjectSettings::default()).unwrap();
    let (lut, _) = env.editor.import_lut(&cube).unwrap();
    env.editor.save_project_as(&folder.join("Corto.astra")).unwrap();
    env.editor.close_project(false).unwrap();

    // Se mueve la carpeta entera: la LUT se encuentra por su ruta relativa.
    let moved = env.root.path().join("Otro disco").join("Corto");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::rename(&folder, &moved).unwrap();
    let report = env.editor.open_project(&moved.join("Corto.astra")).unwrap();
    let l = &report.snapshot.project.luts[0];
    assert_eq!((l.id, l.name.as_str()), (lut, "Cálido"));
    assert!(l.path.starts_with(&moved), "{}", l.path.display());
    assert_eq!(env.editor.lut_table(lut).unwrap().size, 2);

    // Recopilar medios también la copia junto al proyecto.
    let outside = env.workdir("Fuera").join("Frío.cube");
    std::fs::write(&outside, "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n0.5 0.5 1\n").unwrap();
    let (cold, _) = env.editor.import_lut(&outside).unwrap();
    env.editor.collect_media(None).unwrap();
    env.wait();
    let snap = env.editor.snapshot().unwrap();
    let c = snap.project.luts.iter().find(|l| l.id == cold).unwrap();
    assert!(c.path.starts_with(moved.join("Corto - Medios")), "{}", c.path.display());
    assert!(outside.is_file(), "el original sigue en su sitio");

    // Una LUT perdida se puede localizar en otro sitio.
    std::fs::remove_file(&c.path).unwrap();
    assert!(env.editor.lut_table(cold).is_err());
    let found = env.workdir("Rescate").join("Frío.cube");
    std::fs::copy(&outside, &found).unwrap();
    let snap = env.editor.relink_lut(cold, &found).unwrap();
    assert_eq!(snap.project.luts.iter().find(|l| l.id == cold).unwrap().path, found);
    assert_eq!(env.editor.lut_table(cold).unwrap().size, 2);
    // Un archivo que no es una LUT no sirve para localizarla.
    let junk = env.workdir("Rescate").join("nada.cube");
    std::fs::write(&junk, "hola").unwrap();
    assert!(env.editor.relink_lut(cold, &junk).is_err());
}

#[test]
fn recovery_copy_is_written_for_every_project_even_with_equal_revisions() {
    let env = TestEnv::new();
    env.editor.new_project("Primero", ProjectSettings::default()).unwrap();
    env.editor.create_bin("A", None).unwrap();
    let last = env.editor.autosave_if_needed(0).unwrap().expect("copia del primero");
    env.editor.close_project(true).unwrap();

    // El segundo proyecto llega al mismo número de revisión que el último copiado.
    env.editor.new_project("Segundo", ProjectSettings::default()).unwrap();
    env.editor.create_bin("B", None).unwrap();
    assert_eq!(env.editor.snapshot().unwrap().revision, last);
    env.editor.autosave_if_needed(last).unwrap();

    let offers = env.restart().recoveries();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].project_name, "Segundo");
}

#[test]
fn recovering_the_open_project_keeps_the_copy_until_it_is_saved() {
    let env = TestEnv::new();
    let path = env.workdir("p").join("p.astra");
    env.editor.new_project("P", ProjectSettings::default()).unwrap();
    env.editor.save_project_as(&path).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    env.editor.create_bin("Sin guardar", None).unwrap();
    env.editor.autosave_if_needed(0).unwrap().unwrap();

    // Tras un cierre inesperado se abre el archivo, se ofrece la copia y se acepta.
    let again = env.restart();
    let info = again.open_project(&path).unwrap().recovery.expect("se ofrece la copia");
    again.recover(info.project_id).unwrap();

    // Y si vuelve a cerrarse antes de guardar, la copia sigue ahí.
    assert_eq!(env.restart().recoveries().len(), 1);
}

#[test]
fn opening_another_project_does_not_cancel_an_export() {
    use astra_core::jobs::{JobKind, JobState};
    use std::time::Duration;

    let env = TestEnv::new();
    env.editor.new_project("Uno", ProjectSettings::default()).unwrap();
    let slow = |ctx: &astra_core::jobs::JobContext| {
        for _ in 0..40 {
            ctx.check()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    };
    let jobs = env.editor.job_manager();
    let export = jobs.spawn(JobKind::Export, "Exportar", None, slow);
    let import = jobs.spawn(JobKind::Import, "Importar", None, slow);
    std::thread::sleep(Duration::from_millis(50));
    env.editor.new_project("Dos", ProjectSettings::default()).unwrap();
    env.editor.close_project(false).unwrap();
    assert!(env.editor.clear_cache().is_err(), "la exportación usa la caché");
    env.wait();
    assert_eq!(jobs.info(export).unwrap().state, JobState::Succeeded);
    assert_eq!(jobs.info(import).unwrap().state, JobState::Cancelled);
}

#[test]
fn a_second_window_does_not_delete_an_export_in_progress() {
    let env = TestEnv::new();
    let work = env.root.path().join("cache").join("export-tmp").join("en-curso");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("mezcla.f32"), b"audio").unwrap();
    let _second = env.restart();
    assert!(work.join("mezcla.f32").is_file());
}
