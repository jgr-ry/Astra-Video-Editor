//! Ajustes de la aplicación (no del proyecto), guardados en la carpeta de configuración.

use crate::project::format::write_atomic;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: Theme,
    /// Color de acento en formato `#rrggbb`.
    pub accent_color: String,
    pub autosave_enabled: bool,
    /// Intervalo de autoguardado en segundos (30–1800).
    pub autosave_interval_secs: u32,
    /// Generar proxies automáticamente para los medios que la vista previa no reproduce.
    pub auto_proxy: bool,
    /// Reducir animaciones de la interfaz.
    pub reduce_motion: bool,
    /// Buscar versiones nuevas al abrir y cada 6 horas.
    pub check_updates: bool,
    /// Descargarlas de fondo e instalarlas cuando nadie usa el equipo.
    pub auto_update: bool,
    /// Transiciones, animaciones y efectos marcados como favoritos (p. ej. `transition:dissolve`).
    pub favorites: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            accent_color: "#5b8cff".into(),
            autosave_enabled: true,
            autosave_interval_secs: 120,
            auto_proxy: true,
            reduce_motion: false,
            check_updates: true,
            auto_update: true,
            favorites: Vec::new(),
        }
    }
}

impl AppSettings {
    /// Corrige valores fuera de rango en lugar de fallar (archivo editado a mano).
    pub fn sanitized(mut self) -> Self {
        self.autosave_interval_secs = self.autosave_interval_secs.clamp(30, 1800);
        if !is_hex_color(&self.accent_color) {
            self.accent_color = Self::default().accent_color;
        }
        let mut seen = std::collections::HashSet::new();
        self.favorites.retain(|f| !f.is_empty() && f.len() <= 64 && seen.insert(f.clone()));
        self.favorites.truncate(200);
        self
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            path: config_dir.join("settings.json"),
        }
    }

    /// Lee los ajustes; si el archivo falta o está dañado, usa los predeterminados.
    pub fn load(&self) -> AppSettings {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice::<AppSettings>(&bytes)
                .map(AppSettings::sanitized)
                .unwrap_or_else(|e| {
                    log::warn!("Ajustes dañados, se usan los predeterminados: {e}");
                    AppSettings::default()
                }),
            Err(_) => AppSettings::default(),
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(settings)?, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing_or_broken_and_sanitizes() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path());
        assert_eq!(store.load(), AppSettings::default());
        std::fs::write(dir.path().join("settings.json"), b"{broken").unwrap();
        assert_eq!(store.load(), AppSettings::default());
        std::fs::write(dir.path().join("settings.json"), br#"{"autosaveIntervalSecs": 5, "accentColor": "red"}"#).unwrap();
        let s = store.load();
        assert_eq!(s.autosave_interval_secs, 30);
        assert_eq!(s.accent_color, "#5b8cff");
        // Favoritos: sin repetidos, vacíos ni nombres desmesurados.
        let long = "x".repeat(80);
        std::fs::write(dir.path().join("settings.json"), format!(r#"{{"favorites": ["transition:dissolve", "", "transition:dissolve", "{long}", "effect:fx-shake"]}}"#)).unwrap();
        assert_eq!(store.load().favorites, vec!["transition:dissolve".to_string(), "effect:fx-shake".to_string()]);
        let custom = AppSettings {
            theme: Theme::Light,
            ..AppSettings::default()
        };
        store.save(&custom).unwrap();
        assert_eq!(store.load(), custom);
    }
}
