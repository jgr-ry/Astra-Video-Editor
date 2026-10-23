use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Señal de cancelación compartida entre un trabajo y quien lo controla.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Devuelve `Err(Cancelled)` si se pidió cancelar. Útil entre pasos de un trabajo.
    pub fn check(&self) -> crate::Result<()> {
        if self.is_cancelled() {
            Err(crate::AstraError::Cancelled)
        } else {
            Ok(())
        }
    }
}
