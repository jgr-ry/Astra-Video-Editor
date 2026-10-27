//! Servidor HTTP mínimo que expone el núcleo REAL a las pruebas de la interfaz.
//!
//! Las pruebas de extremo a extremo (Playwright) cargan la interfaz en Chromium
//! sin Tauri; el arnés reenvía aquí los comandos que la aplicación enviaría por
//! IPC, de modo que las ediciones, el deshacer o la biblioteca usan el mismo
//! código que la aplicación de escritorio.
//!
//! Uso: cargo run -p astra-core --example harness_server -- <carpeta-fixture> [--port 1431]
//!
//! Rutas:
//!   GET  /health            listo para recibir peticiones
//!   POST /reset             abre una copia limpia de <fixture>/Pruebas.astra
//!   POST /invoke/<comando>  cuerpo JSON con los argumentos (camelCase, como en Tauri)
//!   GET  /events            eventos pendientes del núcleo (y los vacía)
//!
//! Solo escucha en 127.0.0.1 y no forma parte de la aplicación.

use astra_core::events::{EventSink, JobEvent, Notice, ProjectChanged};
use astra_core::project::ProjectSettings;
use astra_core::render::ExportSettings;
use astra_core::timeline::style::TextSpec;
use astra_core::settings::AppSettings;
use astra_core::timeline::ops::TimelineOp;
use astra_core::{AppPaths, AstraError, Editor, ErrorPayload};
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Default)]
struct QueueSink(Mutex<Vec<Value>>);

impl QueueSink {
    fn push(&self, event: &str, payload: impl serde::Serialize) {
        self.0.lock().push(json!({ "event": event, "payload": payload }));
    }
}

impl EventSink for QueueSink {
    fn job(&self, event: JobEvent) {
        self.push("astra://job", event);
    }
    fn project_changed(&self, event: ProjectChanged) {
        self.push("astra://project-changed", event);
    }
    fn notice(&self, notice: Notice) {
        self.push("astra://notice", notice);
    }
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, ErrorPayload> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| ErrorPayload {
        code: "invalid_args".into(),
        message: format!("Argumento «{key}» no válido: {e}"),
    })
}

fn ok<T: serde::Serialize>(r: Result<T, AstraError>) -> Result<Value, ErrorPayload> {
    r.map(|v| serde_json::to_value(v).expect("serializar")).map_err(|e| e.to_payload())
}

fn created(r: Result<(Uuid, astra_core::session::ProjectSnapshot), AstraError>) -> Result<Value, ErrorPayload> {
    r.map(|(id, snapshot)| json!({ "id": id, "snapshot": snapshot })).map_err(|e| e.to_payload())
}

/// Mismos nombres y argumentos que los comandos de `src-tauri/src/commands.rs`.
fn dispatch(editor: &Editor, cmd: &str, a: &Value) -> Result<Value, ErrorPayload> {
    match cmd {
        "get_settings" => ok(Ok(editor.settings())),
        "update_settings" => ok(editor.update_settings(arg::<AppSettings>(a, "settings")?)),
        "list_templates" => ok(Ok(editor.templates())),
        "recent_projects" => ok(Ok(editor.recent_projects())),
        "cache_info" => ok(Ok(editor.cache_info())),
        "project_snapshot" => ok(Ok(editor.snapshot().ok())),
        "new_project" => ok(editor.new_project(&arg::<String>(a, "name")?, arg::<ProjectSettings>(a, "settings")?)),
        "save_project" => ok(editor.save_project()),
        "close_project" => ok(editor.close_project(arg(a, "discard")?)),
        "rename_project" => ok(editor.rename_project(&arg::<String>(a, "name")?)),
        "update_project_settings" => ok(editor.update_project_settings(arg(a, "settings")?)),
        "undo" => ok(editor.undo()),
        "redo" => ok(editor.redo()),
        "list_recoveries" => ok(Ok(editor.recoveries())),
        "import_media" => ok(editor.import(arg(a, "paths")?, arg(a, "binId")?)),
        "list_jobs" => ok(Ok(editor.jobs())),
        "cancel_job" => ok(Ok(editor.cancel_job(arg(a, "id")?))),
        "rename_media" => ok(editor.rename_media(arg(a, "id")?, &arg::<String>(a, "name")?)),
        "set_favorite" => ok(editor.set_favorite(&arg::<Vec<Uuid>>(a, "ids")?, arg(a, "favorite")?)),
        "move_media" => ok(editor.move_media_to_bin(&arg::<Vec<Uuid>>(a, "ids")?, arg(a, "binId")?)),
        "remove_media" => ok(editor.remove_media(&arg::<Vec<Uuid>>(a, "ids")?)),
        "generate_proxy" => ok(editor.generate_proxy(arg(a, "id")?)),
        "timeline_edit" => ok(editor.timeline_edit(arg::<TimelineOp>(a, "op")?)),
        "export_options" => ok(editor.export_options()),
        "import_subtitles" => ok(editor.import_subtitles(&arg::<PathBuf>(a, "path")?)),
        "export_subtitles" => ok(editor.export_subtitles(arg(a, "trackId")?, &arg::<PathBuf>(a, "path")?)),
        "normalize_audio" => ok(editor.normalize_audio(arg(a, "clipIds")?, arg(a, "targetLufs")?)),
        "process_clip" => ok(editor.process_clip(arg(a, "clipId")?, arg(a, "process")?)),
        "duck_under_voice" => ok(editor.duck_under_voice(arg(a, "clipId")?, arg(a, "duckDb")?)),
        "mark_beats" => ok(editor.mark_beats(arg(a, "clipId")?, arg(a, "every")?)),
        "remove_silences" => ok(editor.remove_silences(arg(a, "clipId")?, arg(a, "thresholdDb")?, arg(a, "minSilence")?)),
        "split_scenes" => ok(editor.split_scenes(arg(a, "clipId")?, arg(a, "threshold")?)),
        "capture_frame" => ok(editor.capture_frame(arg(a, "frame")?, &arg::<PathBuf>(a, "path")?)),
        "text_preview" => ok(editor.text_preview(&arg::<TextSpec>(a, "text")?, arg(a, "frameHeight")?)),
        "export_check" => ok(editor.export_check(&arg::<ExportSettings>(a, "settings")?)),
        "start_export" => ok(editor.export(arg::<ExportSettings>(a, "settings")?)),
        "import_lut" => created(editor.import_lut(&arg::<PathBuf>(a, "path")?)),
        "lut_table" => ok(editor.lut_table(arg(a, "id")?)),
        "relink_lut" => ok(editor.relink_lut(arg(a, "id")?, &arg::<PathBuf>(a, "path")?)),
        "remove_lut" => ok(editor.remove_lut(arg(a, "id")?)),
        "create_bin" => created(editor.create_bin(&arg::<String>(a, "name")?, arg(a, "parentId")?)),
        "rename_bin" => ok(editor.rename_bin(arg(a, "id")?, &arg::<String>(a, "name")?)),
        "move_bin" => ok(editor.move_bin(arg(a, "id")?, arg(a, "parentId")?)),
        "delete_bin" => ok(editor.delete_bin(arg(a, "id")?)),
        "create_collection" => created(editor.create_collection(&arg::<String>(a, "name")?, &arg::<Vec<Uuid>>(a, "mediaIds")?)),
        "rename_collection" => ok(editor.rename_collection(arg(a, "id")?, &arg::<String>(a, "name")?)),
        "delete_collection" => ok(editor.delete_collection(arg(a, "id")?)),
        "add_to_collection" => ok(editor.add_to_collection(arg(a, "id")?, &arg::<Vec<Uuid>>(a, "mediaIds")?)),
        "remove_from_collection" => ok(editor.remove_from_collection(arg(a, "id")?, &arg::<Vec<Uuid>>(a, "mediaIds")?)),
        _ => Err(ErrorPayload { code: "harness".into(), message: format!("Comando no disponible en el arnés: {cmd}") }),
    }
}

fn reset(editor: &Editor, fixture: &Path, work: &Path) -> Result<Value, ErrorPayload> {
    let source = fixture.join("Pruebas.astra");
    // La preparación de datos (global-setup) puede terminar después de arrancar el servidor.
    let deadline = Instant::now() + Duration::from_secs(240);
    while !source.exists() || !fixture.join("snapshot.json").exists() {
        if Instant::now() > deadline {
            return Err(ErrorPayload { code: "harness".into(), message: format!("No existe {}", source.display()) });
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    editor.job_manager().cancel_all();
    editor.close_project(true).map_err(|e| e.to_payload())?;
    std::fs::create_dir_all(work).ok();
    let copy = work.join("Pruebas.astra");
    std::fs::copy(&source, &copy).map_err(|e| ErrorPayload { code: "io".into(), message: e.to_string() })?;
    let report = editor.open_project(&copy).map_err(|e| e.to_payload())?;
    Ok(serde_json::to_value(report.snapshot).expect("serializar"))
}

fn main() {
    let mut fixture: Option<PathBuf> = None;
    let mut port: u16 = 1431;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--port") => port = args.next().and_then(|p| p.to_str()?.parse().ok()).expect("puerto"),
            _ => fixture = Some(PathBuf::from(a)),
        }
    }
    let fixture = fixture.expect("Uso: harness_server <carpeta-fixture> [--port N]");
    let fixture = std::path::absolute(&fixture).unwrap_or(fixture);
    let tmp = std::env::temp_dir().join(format!("astra-harness-{}", std::process::id()));
    let sink = Arc::new(QueueSink::default());
    let editor = Editor::new(
        AppPaths {
            config_dir: tmp.join("config"),
            data_dir: tmp.join("data"),
            cache_dir: fixture.join("cache"),
            ffmpeg_search_dirs: vec![],
        },
        sink.clone(),
    );

    let server = tiny_http::Server::http(("127.0.0.1", port)).expect("abrir puerto");
    eprintln!("Arnés de astra-core en http://127.0.0.1:{port}");
    let cors = tiny_http::Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap();
    let json_type = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();

    for mut req in server.incoming_requests() {
        let url = req.url().to_string();
        let mut body = String::new();
        let _ = req.as_reader().read_to_string(&mut body);
        let (status, value): (u16, Value) = if url == "/health" {
            (200, json!("ok"))
        } else if url == "/events" {
            (200, Value::Array(std::mem::take(&mut *sink.0.lock())))
        } else if url == "/reset" {
            sink.0.lock().clear();
            match reset(&editor, &fixture, &tmp.join("work")) {
                Ok(v) => (200, v),
                Err(e) => (500, serde_json::to_value(e).unwrap()),
            }
        } else if let Some(cmd) = url.strip_prefix("/invoke/") {
            let args: Value = if body.trim().is_empty() { json!({}) } else { serde_json::from_str(&body).unwrap_or(json!({})) };
            match dispatch(&editor, cmd, &args) {
                Ok(v) => (200, v),
                Err(e) => (400, serde_json::to_value(e).unwrap()),
            }
        } else {
            (404, json!({ "code": "not_found", "message": url }))
        };
        let resp = tiny_http::Response::from_string(value.to_string())
            .with_status_code(status)
            .with_header(cors.clone())
            .with_header(json_type.clone());
        let _ = req.respond(resp);
    }
    editor.shutdown();
}
