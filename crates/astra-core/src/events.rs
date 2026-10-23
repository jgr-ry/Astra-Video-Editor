//! Eventos que el núcleo envía a la interfaz.
//!
//! El núcleo no conoce Tauri: emite eventos a través de un [`EventSink`] que la
//! aplicación implementa (reenviándolos a la ventana) y que las pruebas registran.

use crate::error::ErrorPayload;
use crate::jobs::{JobId, JobInfo};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum JobEvent {
    Queued(JobInfo),
    Started { id: JobId },
    Progress { id: JobId, progress: Option<f64>, message: Option<String> },
    Finished { id: JobId, outcome: JobOutcome },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "status", content = "error")]
pub enum JobOutcome {
    Succeeded,
    Failed(ErrorPayload),
    Cancelled,
}

/// Aviso de que el proyecto cambió (la interfaz pide una instantánea nueva).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectChanged {
    pub revision: u64,
}

/// Aviso no bloqueante para el usuario (archivo omitido, duplicado…).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub level: NoticeLevel,
    pub title: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

pub trait EventSink: Send + Sync + 'static {
    fn job(&self, event: JobEvent);
    fn project_changed(&self, event: ProjectChanged);
    fn notice(&self, notice: Notice);
}

/// Sumidero que descarta todo (útil en herramientas sin interfaz).
pub struct NullSink;

impl EventSink for NullSink {
    fn job(&self, _: JobEvent) {}
    fn project_changed(&self, _: ProjectChanged) {}
    fn notice(&self, _: Notice) {}
}

/// Utilidades para pruebas (también las usan las pruebas de integración).
pub mod testing {
    use super::*;
    use parking_lot::Mutex;

    /// Registra los eventos para inspeccionarlos en las pruebas.
    #[derive(Default)]
    pub struct RecordingSink {
        pub jobs: Mutex<Vec<JobEvent>>,
        pub changes: Mutex<Vec<ProjectChanged>>,
        pub notices: Mutex<Vec<Notice>>,
    }

    impl RecordingSink {
        pub fn finished_count(&self) -> usize {
            self.jobs.lock().iter().filter(|e| matches!(e, JobEvent::Finished { .. })).count()
        }
        pub fn notice_titles(&self) -> Vec<String> {
            self.notices.lock().iter().map(|n| n.title.clone()).collect()
        }
    }

    impl EventSink for RecordingSink {
        fn job(&self, e: JobEvent) {
            self.jobs.lock().push(e);
        }
        fn project_changed(&self, e: ProjectChanged) {
            self.changes.lock().push(e);
        }
        fn notice(&self, n: Notice) {
            self.notices.lock().push(n);
        }
    }
}
