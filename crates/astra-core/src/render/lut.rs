//! LUT 3D en formato `.cube` (Adobe / DaVinci Resolve): lectura y aplicación.
//!
//! La tabla se guarda cuantizada a 8 bits, igual que la textura que usa la vista
//! previa (WebGL), y se interpola de forma trilineal con los centros de las
//! celdas en los mismos sitios. Así la vista previa y la exportación coinciden.

use crate::{AstraError, Result};
use serde::Serialize;
use std::path::Path;

/// Tamaño máximo admitido (65³ es el mayor habitual).
pub const MAX_SIZE: usize = 65;
/// Tamaño máximo del archivo (un 65³ con decimales largos ronda los 8 MB).
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// LUT 3D lista para aplicar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lut3d {
    /// Celdas por eje.
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// RGB de 8 bits; el rojo varía más deprisa, luego el verde y luego el azul.
    pub rgb: Vec<u8>,
}

fn bad(line: usize, msg: &str) -> AstraError {
    AstraError::InvalidInput(format!("El archivo LUT no es válido (línea {line}): {msg}"))
}

impl Lut3d {
    /// Lee un `.cube` del disco.
    pub fn load(path: &Path) -> Result<Self> {
        let meta = std::fs::metadata(path).map_err(|_| AstraError::NotFound(path.to_path_buf()))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(AstraError::InvalidInput("El archivo LUT es demasiado grande.".into()));
        }
        let bytes = std::fs::read(path)?;
        Self::parse(&String::from_utf8_lossy(&bytes))
    }

    /// Lee el texto de un `.cube`.
    pub fn parse(text: &str) -> Result<Self> {
        let mut size: Option<usize> = None;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut rgb: Vec<u8> = Vec::new();
        let mut rows = 0usize;
        let three = |parts: &[&str], line: usize| -> Result<[f32; 3]> {
            if parts.len() != 3 {
                return Err(bad(line, "se esperaban tres números"));
            }
            let mut v = [0.0f32; 3];
            for (i, p) in parts.iter().enumerate() {
                v[i] = p.parse::<f32>().map_err(|_| bad(line, "número no válido"))?;
                if !v[i].is_finite() {
                    return Err(bad(line, "número no válido"));
                }
            }
            Ok(v)
        };
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let l = raw.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            let parts: Vec<&str> = l.split_whitespace().collect();
            let key = parts[0];
            if key.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                match key {
                    "TITLE" => {}
                    "LUT_3D_SIZE" => {
                        let n: usize = parts.get(1).and_then(|s| s.parse().ok()).ok_or_else(|| bad(line, "tamaño no válido"))?;
                        if !(2..=MAX_SIZE).contains(&n) {
                            return Err(bad(line, &format!("el tamaño debe estar entre 2 y {MAX_SIZE}")));
                        }
                        size = Some(n);
                        rgb.reserve(n * n * n * 3);
                    }
                    "LUT_1D_SIZE" => return Err(AstraError::InvalidInput("Astra solo admite LUT 3D (este archivo es una LUT 1D).".into())),
                    "DOMAIN_MIN" => domain_min = three(&parts[1..], line)?,
                    "DOMAIN_MAX" => domain_max = three(&parts[1..], line)?,
                    "LUT_3D_INPUT_RANGE" => {
                        let lo: f32 = parts.get(1).and_then(|s| s.parse().ok()).ok_or_else(|| bad(line, "rango no válido"))?;
                        let hi: f32 = parts.get(2).and_then(|s| s.parse().ok()).ok_or_else(|| bad(line, "rango no válido"))?;
                        domain_min = [lo; 3];
                        domain_max = [hi; 3];
                    }
                    // Otras palabras clave (p. ej. de Resolve) no cambian la tabla.
                    _ => {}
                }
                continue;
            }
            let n = size.ok_or_else(|| bad(line, "falta LUT_3D_SIZE antes de los datos"))?;
            if rows >= n * n * n {
                return Err(bad(line, "hay más filas de las que indica LUT_3D_SIZE"));
            }
            for v in three(&parts, line)? {
                rgb.push(quantize(v));
            }
            rows += 1;
        }
        let n = size.ok_or_else(|| AstraError::InvalidInput("El archivo no es una LUT 3D (falta LUT_3D_SIZE).".into()))?;
        if rows != n * n * n {
            return Err(AstraError::InvalidInput(format!("El archivo LUT está incompleto: tiene {rows} filas de {}.", n * n * n)));
        }
        for c in 0..3 {
            if domain_max[c] <= domain_min[c] {
                return Err(AstraError::InvalidInput("El dominio de la LUT no es válido.".into()));
            }
        }
        Ok(Self { size: n, domain_min, domain_max, rgb })
    }

    /// Color (0–1) de la tabla en la celda `(r, g, b)`.
    fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        let i = ((b * self.size + g) * self.size + r) * 3;
        [self.rgb[i] as f32 / 255.0, self.rgb[i + 1] as f32 / 255.0, self.rgb[i + 2] as f32 / 255.0]
    }

    /// Aplica la LUT a un color (0–1) con interpolación trilineal.
    pub fn sample(&self, c: [f32; 3]) -> [f32; 3] {
        let n1 = (self.size - 1) as f32;
        let mut idx = [0usize; 3];
        let mut frac = [0f32; 3];
        for k in 0..3 {
            let t = ((c[k] - self.domain_min[k]) / (self.domain_max[k] - self.domain_min[k])).clamp(0.0, 1.0) * n1;
            let i = (t.floor() as usize).min(self.size - 2);
            idx[k] = i;
            frac[k] = t - i as f32;
        }
        let [r, g, b] = idx;
        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let plane = |b: usize| {
            let lo = lerp(self.at(r, g, b), self.at(r + 1, g, b), frac[0]);
            let hi = lerp(self.at(r, g + 1, b), self.at(r + 1, g + 1, b), frac[0]);
            lerp(lo, hi, frac[1])
        };
        lerp(plane(b), plane(b + 1), frac[2])
    }

    /// Aplica la LUT a una imagen RGBA (sin premultiplicar), mezclada con el
    /// original según `intensity` (0–1).
    pub fn apply_rgba(&self, px: &mut [u8], intensity: f64) {
        let k = intensity.clamp(0.0, 1.0) as f32;
        if k <= 0.0 {
            return;
        }
        for p in px.chunks_exact_mut(4) {
            if p[3] == 0 {
                continue;
            }
            let c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
            let o = self.sample(c);
            for i in 0..3 {
                p[i] = ((c[i] + (o[i] - c[i]) * k) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn quantize(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LUT que invierte los colores (2³).
    pub const INVERT: &str = "TITLE \"Invertir\"\n# comentario\nLUT_3D_SIZE 2\n1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n";

    #[test]
    fn reads_cube_files_with_red_varying_fastest() {
        let l = Lut3d::parse(INVERT).unwrap();
        assert_eq!(l.size, 2);
        assert_eq!(l.at(1, 0, 0), [0.0, 1.0, 1.0]);
        assert_eq!(l.at(0, 1, 1), [1.0, 0.0, 0.0]);
        // Trilineal: el gris medio sigue en el gris medio; los extremos se invierten.
        let mid = l.sample([0.5, 0.5, 0.5]);
        assert!(mid.iter().all(|v| (v - 0.5).abs() < 1e-6));
        assert_eq!(l.sample([0.2, 0.6, 1.0]).map(|v| (v * 100.0).round() / 100.0), [0.8, 0.4, 0.0]);
    }

    #[test]
    fn applies_with_intensity_and_keeps_transparent_pixels() {
        let l = Lut3d::parse(INVERT).unwrap();
        let mut px = vec![200, 100, 0, 255, 10, 20, 30, 0];
        l.apply_rgba(&mut px, 1.0);
        assert_eq!(px, vec![55, 155, 255, 255, 10, 20, 30, 0]);
        let mut half = vec![200, 100, 0, 255];
        l.apply_rgba(&mut half, 0.5);
        assert_eq!(half, vec![128, 128, 128, 255]);
    }

    #[test]
    fn identity_lut_and_domain() {
        // Identidad 3³ con dominio 0–2: el valor 1 cae en la celda central.
        let mut s = String::from("LUT_3D_SIZE 3\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\n");
        for b in 0..3 {
            for g in 0..3 {
                for r in 0..3 {
                    s += &format!("{} {} {}\n", r as f32 / 2.0, g as f32 / 2.0, b as f32 / 2.0);
                }
            }
        }
        let l = Lut3d::parse(&s).unwrap();
        let out = l.sample([0.5, 0.25, 1.0]);
        assert!((out[0] - 0.25).abs() < 0.003 && (out[1] - 0.125).abs() < 0.003 && (out[2] - 0.5).abs() < 0.003, "{out:?}");
    }

    #[test]
    fn rejects_broken_files_with_a_clear_reason() {
        assert!(Lut3d::parse("LUT_1D_SIZE 4\n0 0 0\n").unwrap_err().to_string().contains("1D"));
        assert!(Lut3d::parse("0 0 0\n").is_err(), "datos sin tamaño");
        assert!(Lut3d::parse("LUT_3D_SIZE 2\n0 0 0\n").unwrap_err().to_string().contains("incompleto"));
        assert!(Lut3d::parse("LUT_3D_SIZE 2\n0 0 x\n").is_err());
        assert!(Lut3d::parse("LUT_3D_SIZE 200\n").is_err());
        assert!(Lut3d::parse("").is_err());
    }
}
