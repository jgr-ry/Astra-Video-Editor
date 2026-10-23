//! Plantillas de proyecto: configuraciones de partida habituales.

use super::ProjectSettings;
use crate::rational::Rational;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Relación de aspecto para mostrar (`16:9`, `9:16`…).
    pub aspect: &'static str,
    pub settings: ProjectSettings,
}

fn s(width: u32, height: u32, fps: Rational) -> ProjectSettings {
    ProjectSettings {
        width,
        height,
        frame_rate: fps,
        ..ProjectSettings::default()
    }
}

pub fn templates() -> Vec<ProjectTemplate> {
    let fps30 = Rational::integer(30);
    let fps25 = Rational::integer(25);
    let fps24 = Rational::integer(24);
    let fps60 = Rational::integer(60);
    vec![
        ProjectTemplate { id: "hd-1080p30", name: "Full HD", description: "YouTube y uso general", aspect: "16:9", settings: s(1920, 1080, fps30) },
        ProjectTemplate { id: "hd-1080p25", name: "Full HD PAL", description: "Televisión y vídeo europeo", aspect: "16:9", settings: s(1920, 1080, fps25) },
        ProjectTemplate { id: "hd-1080p24", name: "Cine", description: "Movimiento cinematográfico", aspect: "16:9", settings: s(1920, 1080, fps24) },
        ProjectTemplate { id: "hd-1080p60", name: "Full HD 60", description: "Videojuegos y deporte", aspect: "16:9", settings: s(1920, 1080, fps60) },
        ProjectTemplate { id: "uhd-2160p30", name: "4K UHD", description: "Máxima calidad", aspect: "16:9", settings: s(3840, 2160, fps30) },
        ProjectTemplate { id: "vertical-1080x1920", name: "Vertical", description: "Shorts, Reels y TikTok", aspect: "9:16", settings: s(1080, 1920, fps30) },
        ProjectTemplate { id: "square-1080", name: "Cuadrado", description: "Publicaciones cuadradas", aspect: "1:1", settings: s(1080, 1080, fps30) },
        ProjectTemplate { id: "portrait-1080x1350", name: "Retrato 4:5", description: "Feed de Instagram", aspect: "4:5", settings: s(1080, 1350, fps30) },
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_templates_are_valid_and_unique() {
        let t = super::templates();
        let mut ids: Vec<_> = t.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), t.len());
        for tpl in t {
            tpl.settings.validate().unwrap_or_else(|e| panic!("{}: {e}", tpl.id));
        }
    }
}
