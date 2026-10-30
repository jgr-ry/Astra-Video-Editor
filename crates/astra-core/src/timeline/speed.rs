//! Curvas de velocidad (rampas): la velocidad de un clip cambia a lo largo de él.
//!
//! Una curva es una velocidad relativa `v(u)` en tramos rectos, normalizada para
//! que su media en `[0, 1]` sea 1, y que fuera de ese intervalo sigue con la
//! velocidad de su extremo. Cada clip usa una ventana `[from, to]` de la curva:
//! al aplicarla es `[0, 1]`; al dividir o recortar, cada parte se queda con su
//! trozo, así el contenido sigue exactamente donde estaba. La velocidad del clip
//! (`speed`) es su velocidad media, así que el tramo de medio que recorre sigue
//! siendo `duración × speed`, como sin curva.

use super::{Frame, TimeBase};
use serde::{Deserialize, Serialize};

/// Momento del medio (µs) que se ve a `local` fotogramas del inicio de un clip de
/// `duration` fotogramas con esta curva y velocidad media `speed`.
pub fn source_us(curve: &SpeedCurve, tb: TimeBase, source_in_us: i64, duration: Frame, speed: f64, local: f64) -> f64 {
    let total = tb.frames_to_us(duration) as f64 * speed;
    source_in_us as f64 + total * curve.progress(local / duration as f64)
}

/// Curvas predefinidas (como las de los editores de móvil).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeedPreset {
    /// Montaje: dos acelerones con tramos lentos entre medias.
    Montage,
    /// Héroe: rápido, un momento a cámara muy lenta en el centro y rápido otra vez.
    Hero,
    /// Bala: frena hasta casi pararse en el centro.
    Bullet,
    /// Salto: un acelerón brusco en el centro.
    JumpCut,
    /// Entra muy rápido y se calma.
    FlashIn,
    /// Va normal y acaba muy rápido.
    FlashOut,
    /// Va frenando.
    SlowDown,
    /// Va acelerando.
    SpeedUp,
}

impl SpeedPreset {
    pub const ALL: [SpeedPreset; 8] = [
        Self::Montage,
        Self::Hero,
        Self::Bullet,
        Self::JumpCut,
        Self::FlashIn,
        Self::FlashOut,
        Self::SlowDown,
        Self::SpeedUp,
    ];

    /// Puntos `(u, v)` sin normalizar.
    fn raw(self) -> &'static [(f64, f64)] {
        match self {
            Self::Montage => &[(0.0, 2.2), (0.2, 2.2), (0.3, 0.6), (0.5, 0.6), (0.6, 2.2), (0.75, 2.2), (0.85, 0.6), (1.0, 0.6)],
            Self::Hero => &[(0.0, 1.8), (0.35, 1.8), (0.45, 0.25), (0.6, 0.25), (0.7, 1.8), (1.0, 1.8)],
            Self::Bullet => &[(0.0, 1.5), (0.4, 0.15), (0.6, 0.15), (1.0, 1.5)],
            Self::JumpCut => &[(0.0, 1.0), (0.42, 1.0), (0.5, 4.0), (0.58, 1.0), (1.0, 1.0)],
            Self::FlashIn => &[(0.0, 4.0), (0.35, 1.0), (1.0, 1.0)],
            Self::FlashOut => &[(0.0, 1.0), (0.65, 1.0), (1.0, 4.0)],
            Self::SlowDown => &[(0.0, 2.0), (1.0, 0.4)],
            Self::SpeedUp => &[(0.0, 0.4), (1.0, 2.0)],
        }
    }

    /// Puntos normalizados: la media de la velocidad en `[0, 1]` es 1.
    pub fn points(self) -> Vec<(f64, f64)> {
        let raw = self.raw();
        let area: f64 = raw.windows(2).map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0).sum();
        raw.iter().map(|&(u, v)| (u, v / area)).collect()
    }
}

/// Curva aplicada a un clip: cuál y qué trozo de ella usa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedCurve {
    pub preset: SpeedPreset,
    /// Ventana de la curva que ocupa el clip (`[0, 1]` al aplicarla).
    #[serde(default)]
    pub from: f64,
    #[serde(default = "one")]
    pub to: f64,
}

fn one() -> f64 {
    1.0
}

impl SpeedCurve {
    pub fn new(preset: SpeedPreset) -> Self {
        Self { preset, from: 0.0, to: 1.0 }
    }

    /// Velocidad relativa en `u` (constante fuera de `[0, 1]`).
    pub fn v(&self, u: f64) -> f64 {
        let pts = self.preset.points();
        if u <= pts[0].0 {
            return pts[0].1;
        }
        for w in pts.windows(2) {
            let ((u0, v0), (u1, v1)) = (w[0], w[1]);
            if u <= u1 {
                return if u1 > u0 { v0 + (v1 - v0) * (u - u0) / (u1 - u0) } else { v1 };
            }
        }
        pts[pts.len() - 1].1
    }

    /// Integral de la velocidad relativa desde 0 hasta `u` (`F(1) = 1`).
    pub fn integral(&self, u: f64) -> f64 {
        let pts = self.preset.points();
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        if u <= first.0 {
            return (u - first.0) * first.1;
        }
        let mut acc = 0.0;
        for w in pts.windows(2) {
            let ((u0, v0), (u1, v1)) = (w[0], w[1]);
            if u <= u1 {
                let vu = if u1 > u0 { v0 + (v1 - v0) * (u - u0) / (u1 - u0) } else { v1 };
                return acc + (u - u0) * (v0 + vu) / 2.0;
            }
            acc += (u1 - u0) * (v0 + v1) / 2.0;
        }
        acc + (u - last.0) * last.1
    }

    /// Avance relativo (0 en el inicio de la ventana, 1 al final) en la fracción `x`
    /// de la duración del clip (puede salirse de `[0, 1]`).
    pub fn progress(&self, x: f64) -> f64 {
        let span = self.integral(self.to) - self.integral(self.from);
        if span <= 0.0 || self.to <= self.from {
            return x;
        }
        (self.integral(self.from + (self.to - self.from) * x) - self.integral(self.from)) / span
    }

    /// Velocidad instantánea relativa a la media del clip en la fracción `x` de su duración.
    pub fn relative_speed(&self, x: f64) -> f64 {
        let span = self.integral(self.to) - self.integral(self.from);
        if span <= 0.0 || self.to <= self.from {
            return 1.0;
        }
        self.v(self.from + (self.to - self.from) * x) * (self.to - self.from) / span
    }

    /// Velocidades relativas mínima y máxima dentro de la ventana.
    pub fn range(&self) -> (f64, f64) {
        let mut xs = vec![0.0, 1.0];
        for (u, _) in self.preset.points() {
            if u > self.from && u < self.to {
                xs.push((u - self.from) / (self.to - self.from));
            }
        }
        xs.iter().map(|&x| self.relative_speed(x)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }

    /// Ventana de la parte del clip entre las fracciones `a` y `b` de su duración.
    pub fn window(&self, a: f64, b: f64) -> SpeedCurve {
        let at = |x: f64| self.from + (self.to - self.from) * x;
        SpeedCurve { preset: self.preset, from: at(a), to: at(b) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_average_one_and_integrate_to_one() {
        for p in SpeedPreset::ALL {
            let c = SpeedCurve::new(p);
            assert!((c.integral(1.0) - 1.0).abs() < 1e-12, "{p:?}");
            assert!((c.progress(1.0) - 1.0).abs() < 1e-12 && c.progress(0.0).abs() < 1e-12);
            // La integral crece siempre (la velocidad nunca es cero).
            let mut last = -1.0;
            for i in 0..=100 {
                let f = c.integral(i as f64 / 100.0);
                assert!(f > last, "{p:?}");
                last = f;
            }
        }
    }

    #[test]
    fn splitting_a_window_keeps_the_content_in_place() {
        let c = SpeedCurve::new(SpeedPreset::Hero);
        // Parte izquierda (60 %) y derecha (40 %): sus avances encajan con el del clip entero.
        let a = 0.6;
        let (l, r) = (c.window(0.0, a), c.window(a, 1.0));
        let pa = c.progress(a);
        for i in 0..=10 {
            let x = i as f64 / 10.0;
            assert!((pa * l.progress(x) - c.progress(a * x)).abs() < 1e-12);
            assert!((pa + (1.0 - pa) * r.progress(x) - c.progress(a + (1.0 - a) * x)).abs() < 1e-12);
        }
        // Velocidades: las de la curva entera en el mismo punto (relativas a cada media).
        let s_l = pa / a;
        assert!((l.relative_speed(0.5) * s_l - c.relative_speed(0.3)).abs() < 1e-12);
    }

    #[test]
    fn curves_match_shared_reference_values() {
        // Los mismos valores se comprueban en src/lib/speed.test.ts.
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let h = SpeedCurve::new(SpeedPreset::Hero);
        let w = SpeedCurve::new(SpeedPreset::Montage).window(0.2, 0.7);
        assert!(close(h.progress(0.3), 0.3823008849557522));
        assert!(close(h.relative_speed(0.5), 0.17699115044247787));
        assert!(close(w.progress(0.4), 0.3225806451612904));
        assert!(close(w.relative_speed(0.1), 1.1290322580645162));
        assert!(close(SpeedCurve::new(SpeedPreset::Bullet).integral(0.55), 0.5108695652173915));
        assert!(close(SpeedCurve::new(SpeedPreset::FlashIn).progress(-0.2), -0.5245901639344263));
        let (lo, hi) = w.range();
        assert!(close(lo, 0.4838709677419355) && close(hi, 1.774193548387097));
    }

    #[test]
    fn outside_the_curve_the_end_speeds_continue() {
        let c = SpeedCurve::new(SpeedPreset::SpeedUp);
        let pts = SpeedPreset::SpeedUp.points();
        assert!((c.v(-1.0) - pts[0].1).abs() < 1e-12 && (c.v(3.0) - pts[1].1).abs() < 1e-12);
        assert!((c.integral(1.5) - 1.0 - 0.5 * pts[1].1).abs() < 1e-12);
        let (lo, hi) = c.range();
        assert!((lo - pts[0].1).abs() < 1e-12 && (hi - pts[1].1).abs() < 1e-12);
    }
}
