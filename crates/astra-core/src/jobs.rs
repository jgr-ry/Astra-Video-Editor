//! Cola de trabajos en segundo plano (importación, miniaturas, formas de onda,
//! proxies, recopilación de medios).
//!
//! Cada trabajo corre en su propio hilo, informa de un progreso real y puede
//! cancelarse. Los trabajos pesados de FFmpeg comparten un límite de
//! concurrencia para que la interfaz y la reproducción sigan fluidas.

use crate::cancel::CancelToken;
use crate::events::{EventSink, JobEvent, JobOutcome};
use crate::{AstraError, Result};
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub type JobId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Import,
    Thumbnail,
    Waveform,
    Filmstrip,
    Proxy,
    Collect,
    Relink,
    Export,
    /// Análisis automático (sonoridad, silencios, cambios de plano).
    Analyze,
}

/// Grupo de concurrencia en el que espera turno un trabajo.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotGroup {
    /// Recursos de medios (miniaturas, ondas, proxies): varios a la vez.
    Heavy,
    /// Exportaciones: de una en una, en orden de llegada (la cola de exportación).
    Export,
}

impl JobKind {
    fn slot_group(self) -> Option<SlotGroup> {
        match self {
            JobKind::Thumbnail | JobKind::Waveform | JobKind::Filmstrip | JobKind::Proxy | JobKind::Analyze => Some(SlotGroup::Heavy),
            JobKind::Export => Some(SlotGroup::Export),
            _ => None,
        }
    }
}

struct Slots {
    running: Mutex<usize>,
    freed: Condvar,
    limit: usize,
}

impl Slots {
    fn new(limit: usize) -> Self {
        Self { running: Mutex::new(0), freed: Condvar::new(), limit: limit.max(1) }
    }

    fn acquire(&self, cancel: &CancelToken) -> bool {
        let mut running = self.running.lock();
        while *running >= self.limit {
            if cancel.is_cancelled() {
                return false;
            }
            self.freed.wait_for(&mut running, Duration::from_millis(200));
        }
        if cancel.is_cancelled() {
            return false;
        }
        *running += 1;
        true
    }

    fn release(&self) {
        let mut running = self.running.lock();
        *running = running.saturating_sub(1);
        self.freed.notify_one();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

/// Estado visible de un trabajo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInfo {
    pub id: JobId,
    pub kind: JobKind,
    pub label: String,
    pub state: JobState,
    /// 0–1, o `None` si no se puede calcular.
    pub progress: Option<f64>,
    pub message: Option<String>,
    /// Medio al que afecta, si procede.
    pub media_id: Option<Uuid>,
}

struct JobRecord {
    info: JobInfo,
    cancel: CancelToken,
    finished_at: Option<Instant>,
}

/// Contexto que recibe la función de un trabajo.
pub struct JobContext {
    pub id: JobId,
    pub cancel: CancelToken,
    manager: JobManager,
    last_emit: Mutex<Instant>,
}

impl JobContext {
    /// Informa del progreso (limitado a ~10 eventos por segundo).
    pub fn progress(&self, fraction: Option<f64>, message: Option<String>) {
        let fraction = fraction.map(|f| f.clamp(0.0, 1.0));
        {
            let mut jobs = self.manager.inner.jobs.lock();
            if let Some(rec) = jobs.get_mut(&self.id) {
                rec.info.progress = fraction;
                if message.is_some() {
                    rec.info.message = message.clone();
                }
            }
        }
        let mut last = self.last_emit.lock();
        let is_final = fraction == Some(1.0);
        if is_final || message.is_some() || last.elapsed() >= Duration::from_millis(100) {
            *last = Instant::now();
            self.manager.inner.sink.job(JobEvent::Progress {
                id: self.id,
                progress: fraction,
                message,
            });
        }
    }

    pub fn check(&self) -> Result<()> {
        self.cancel.check()
    }
}

struct Inner {
    jobs: Mutex<HashMap<JobId, JobRecord>>,
    sink: Arc<dyn EventSink>,
    heavy: Slots,
    export: Slots,
}

/// Gestor de trabajos. Clonarlo es barato (comparte el estado interno).
#[derive(Clone)]
pub struct JobManager {
    inner: Arc<Inner>,
}

impl JobManager {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
        Self::with_heavy_limit(sink, (cores / 2).clamp(1, 4))
    }

    pub fn with_heavy_limit(sink: Arc<dyn EventSink>, heavy_limit: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                jobs: Mutex::new(HashMap::new()),
                sink,
                heavy: Slots::new(heavy_limit),
                export: Slots::new(1),
            }),
        }
    }

    /// Lanza un trabajo. La función devuelve `Ok(())` al terminar, `Err(Cancelled)`
    /// si se canceló o cualquier otro error si falló.
    pub fn spawn<F>(&self, kind: JobKind, label: impl Into<String>, media_id: Option<Uuid>, work: F) -> JobId
    where
        F: FnOnce(&JobContext) -> Result<()> + Send + 'static,
    {
        let id = Uuid::new_v4();
        let cancel = CancelToken::new();
        let info = JobInfo {
            id,
            kind,
            label: label.into(),
            state: JobState::Queued,
            progress: None,
            message: None,
            media_id,
        };
        self.inner.jobs.lock().insert(
            id,
            JobRecord {
                info: info.clone(),
                cancel: cancel.clone(),
                finished_at: None,
            },
        );
        self.inner.sink.job(JobEvent::Queued(info));

        let manager = self.clone();
        std::thread::Builder::new()
            .name(format!("astra-job-{kind:?}"))
            .spawn(move || manager.run(id, kind, cancel, work))
            .expect("no se pudo crear el hilo del trabajo");
        id
    }

    fn run<F>(&self, id: JobId, kind: JobKind, cancel: CancelToken, work: F)
    where
        F: FnOnce(&JobContext) -> Result<()>,
    {
        let slots = kind.slot_group().map(|g| match g {
            SlotGroup::Heavy => &self.inner.heavy,
            SlotGroup::Export => &self.inner.export,
        });
        if let Some(slots) = slots {
            if !slots.acquire(&cancel) {
                self.finish(id, JobOutcome::Cancelled);
                return;
            }
        }
        self.set_state(id, JobState::Running);
        self.inner.sink.job(JobEvent::Started { id });

        let ctx = JobContext {
            id,
            cancel: cancel.clone(),
            manager: self.clone(),
            last_emit: Mutex::new(Instant::now() - Duration::from_secs(1)),
        };
        // Un pánico dentro del trabajo no debe tumbar la aplicación.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&ctx)))
            .unwrap_or_else(|_| Err(AstraError::InvalidInput("error interno inesperado en el trabajo".into())));

        if let Some(slots) = slots {
            slots.release();
        }
        let outcome = match result {
            Ok(()) => JobOutcome::Succeeded,
            Err(AstraError::Cancelled) => JobOutcome::Cancelled,
            Err(e) if cancel.is_cancelled() => {
                log::debug!("Trabajo {id} cancelado ({e})");
                JobOutcome::Cancelled
            }
            Err(e) => {
                log::warn!("Trabajo {kind:?} {id} falló: {e}");
                JobOutcome::Failed(e.to_payload())
            }
        };
        self.finish(id, outcome);
    }

    fn set_state(&self, id: JobId, state: JobState) {
        if let Some(rec) = self.inner.jobs.lock().get_mut(&id) {
            rec.info.state = state;
        }
    }

    fn finish(&self, id: JobId, outcome: JobOutcome) {
        let state = match &outcome {
            JobOutcome::Succeeded => JobState::Succeeded,
            JobOutcome::Failed(_) => JobState::Failed,
            JobOutcome::Cancelled => JobState::Cancelled,
        };
        {
            let mut jobs = self.inner.jobs.lock();
            if let Some(rec) = jobs.get_mut(&id) {
                rec.info.state = state;
                rec.finished_at = Some(Instant::now());
                if state == JobState::Succeeded {
                    rec.info.progress = Some(1.0);
                }
            }
            // Conserva solo los últimos trabajos terminados para el historial.
            prune_finished(&mut jobs, 50);
        }
        self.inner.sink.job(JobEvent::Finished { id, outcome });
    }

    /// Pide cancelar un trabajo. Devuelve `false` si no existe o ya terminó.
    pub fn cancel(&self, id: JobId) -> bool {
        let jobs = self.inner.jobs.lock();
        match jobs.get(&id) {
            Some(rec) if matches!(rec.info.state, JobState::Queued | JobState::Running) => {
                rec.cancel.cancel();
                true
            }
            _ => false,
        }
    }

    /// Cancela todos los trabajos en curso (al cerrar el proyecto o la aplicación).
    pub fn cancel_all(&self) {
        for rec in self.inner.jobs.lock().values() {
            rec.cancel.cancel();
        }
    }

    /// Cancela lo que depende del proyecto abierto. Las exportaciones siguen: usan el
    /// proyecto tal y como estaba al empezar y pueden llevar mucho rato en marcha.
    pub fn cancel_all_but_exports(&self) {
        for rec in self.inner.jobs.lock().values().filter(|r| r.info.kind != JobKind::Export) {
            rec.cancel.cancel();
        }
    }

    /// Hay alguna exportación en marcha o en cola.
    pub fn is_exporting(&self) -> bool {
        self.inner.jobs.lock().values().any(|r| r.info.kind == JobKind::Export && matches!(r.info.state, JobState::Queued | JobState::Running))
    }

    /// Cancela los trabajos pendientes de un medio concreto.
    pub fn cancel_for_media(&self, media_id: Uuid) {
        for rec in self.inner.jobs.lock().values() {
            if rec.info.media_id == Some(media_id) && matches!(rec.info.state, JobState::Queued | JobState::Running) {
                rec.cancel.cancel();
            }
        }
    }

    pub fn list(&self) -> Vec<JobInfo> {
        let mut v: Vec<JobInfo> = self.inner.jobs.lock().values().map(|r| r.info.clone()).collect();
        v.sort_by_key(|j| (j.state != JobState::Running, j.state != JobState::Queued));
        v
    }

    /// `true` si hay un trabajo activo de ese tipo para ese medio (evita duplicados).
    pub fn is_active(&self, kind: JobKind, media_id: Uuid) -> bool {
        self.inner.jobs.lock().values().any(|r| {
            r.info.kind == kind
                && r.info.media_id == Some(media_id)
                && matches!(r.info.state, JobState::Queued | JobState::Running)
        })
    }

    pub fn active_count(&self) -> usize {
        self.inner
            .jobs
            .lock()
            .values()
            .filter(|r| matches!(r.info.state, JobState::Queued | JobState::Running))
            .count()
    }

    /// Espera a que terminen todos los trabajos (uso en pruebas y al cerrar).
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        while self.active_count() > 0 {
            if start.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    pub fn info(&self, id: JobId) -> Option<JobInfo> {
        self.inner.jobs.lock().get(&id).map(|r| r.info.clone())
    }
}

/// Elimina los trabajos terminados más antiguos, conservando los `keep` más recientes.
fn prune_finished(jobs: &mut HashMap<JobId, JobRecord>, keep: usize) {
    let mut finished: Vec<(Instant, JobId)> = jobs
        .iter()
        .filter_map(|(id, r)| r.finished_at.map(|t| (t, *id)))
        .collect();
    if finished.len() > keep {
        finished.sort();
        let excess = finished.len() - keep;
        for (_, id) in finished.into_iter().take(excess) {
            jobs.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::RecordingSink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn reports_success_failure_and_cancellation() {
        let sink = Arc::new(RecordingSink::default());
        let jobs = JobManager::new(sink.clone());

        let ok = jobs.spawn(JobKind::Import, "ok", None, |ctx| {
            ctx.progress(Some(0.5), None);
            Ok(())
        });
        let bad = jobs.spawn(JobKind::Import, "bad", None, |_| Err(AstraError::InvalidInput("x".into())));
        let slow = jobs.spawn(JobKind::Import, "slow", None, |ctx| loop {
            ctx.check()?;
            std::thread::sleep(Duration::from_millis(5));
        });
        std::thread::sleep(Duration::from_millis(50));
        assert!(jobs.cancel(slow));
        assert!(jobs.wait_idle(Duration::from_secs(5)));

        assert_eq!(jobs.info(ok).unwrap().state, JobState::Succeeded);
        assert_eq!(jobs.info(bad).unwrap().state, JobState::Failed);
        assert_eq!(jobs.info(slow).unwrap().state, JobState::Cancelled);
        assert!(!jobs.cancel(ok), "no se cancela algo terminado");
        assert!(sink.finished_count() >= 3);
    }

    #[test]
    fn panics_are_contained() {
        let jobs = JobManager::new(Arc::new(RecordingSink::default()));
        let id = jobs.spawn(JobKind::Import, "panic", None, |_| panic!("boom"));
        assert!(jobs.wait_idle(Duration::from_secs(5)));
        assert_eq!(jobs.info(id).unwrap().state, JobState::Failed);
    }

    #[test]
    fn heavy_jobs_respect_concurrency_limit() {
        let jobs = JobManager::with_heavy_limit(Arc::new(RecordingSink::default()), 2);
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        for _ in 0..6 {
            let (running, peak) = (running.clone(), peak.clone());
            jobs.spawn(JobKind::Thumbnail, "t", None, move |_| {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(40));
                running.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            });
        }
        assert!(jobs.wait_idle(Duration::from_secs(10)));
        assert_eq!(peak.load(Ordering::SeqCst), 2);
    }
}
