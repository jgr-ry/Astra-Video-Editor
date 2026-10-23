//! Reenvía los eventos del núcleo a la ventana como eventos de Tauri.

use astra_core::events::{EventSink, JobEvent, Notice, ProjectChanged};
use tauri::{AppHandle, Emitter};

pub const EVENT_JOB: &str = "astra://job";
pub const EVENT_PROJECT_CHANGED: &str = "astra://project-changed";
pub const EVENT_NOTICE: &str = "astra://notice";
pub const EVENT_CLOSE_REQUESTED: &str = "astra://close-requested";

pub struct TauriSink {
    app: AppHandle,
}

impl TauriSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriSink {
    fn job(&self, event: JobEvent) {
        if let Err(e) = self.app.emit(EVENT_JOB, event) {
            log::warn!("No se pudo emitir el evento de trabajo: {e}");
        }
    }

    fn project_changed(&self, event: ProjectChanged) {
        let _ = self.app.emit(EVENT_PROJECT_CHANGED, event);
    }

    fn notice(&self, notice: Notice) {
        let _ = self.app.emit(EVENT_NOTICE, notice);
    }
}
