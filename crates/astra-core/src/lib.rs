//! # astra-core
//!
//! Núcleo de Astra Video Editor. Contiene toda la lógica que no es interfaz:
//! el formato de proyecto, la biblioteca multimedia, la integración con
//! FFmpeg, los trabajos en segundo plano, el autoguardado y la recuperación.
//!
//! No depende de Tauri ni de ninguna librería gráfica, de modo que se prueba
//! con medios reales desde `cargo test` en cualquier sistema con FFmpeg.

pub mod analysis;
pub mod cancel;
pub mod editor;
pub mod error;
pub mod events;
pub mod ffmpeg;
pub mod jobs;
pub mod media;
pub mod project;
pub mod rational;
pub mod recent;
pub mod recovery;
pub mod render;
pub mod session;
pub mod settings;
pub mod subtitles;
pub mod timeline;

pub use editor::{AppPaths, Editor};
pub use error::{AstraError, ErrorPayload, Result};
pub use rational::Rational;

/// Versión de la aplicación que se graba en los proyectos.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
