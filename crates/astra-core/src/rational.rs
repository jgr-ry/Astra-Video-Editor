//! Números racionales para frecuencias de fotogramas y bases de tiempo.
//!
//! Las frecuencias NTSC (29,97 = 30000/1001) no se pueden representar con
//! exactitud en coma flotante, así que el proyecto las guarda como fracción.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    /// Crea una fracción normalizada (denominador positivo, máximo común divisor 1).
    /// Devuelve `None` si el denominador es cero.
    pub fn new(num: i64, den: i64) -> Option<Self> {
        if den == 0 {
            return None;
        }
        let sign = if den < 0 { -1 } else { 1 };
        let g = gcd(num.unsigned_abs(), den.unsigned_abs()).max(1) as i64;
        Some(Self {
            num: sign * num / g,
            den: sign * den / g,
        })
    }

    pub const fn integer(n: i64) -> Self {
        Self { num: n, den: 1 }
    }

    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    pub fn is_positive(self) -> bool {
        self.num > 0 && self.den > 0
    }

    /// Interpreta el formato de FFmpeg `"30000/1001"`, o un número simple.
    /// Devuelve `None` para `"0/0"` y valores no positivos.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let r = match s.split_once('/') {
            Some((n, d)) => Self::new(n.trim().parse().ok()?, d.trim().parse().ok()?)?,
            None => {
                let v: f64 = s.parse().ok()?;
                Self::from_f64(v)?
            }
        };
        r.is_positive().then_some(r)
    }

    /// Aproxima un valor decimal, reconociendo las frecuencias NTSC habituales.
    pub fn from_f64(v: f64) -> Option<Self> {
        if !v.is_finite() || v <= 0.0 {
            return None;
        }
        for base in [24i64, 30, 48, 60, 120, 240] {
            let ntsc = base as f64 * 1000.0 / 1001.0;
            if (v - ntsc).abs() < 0.005 {
                return Self::new(base * 1000, 1001);
            }
        }
        Self::new((v * 1000.0).round() as i64, 1000)
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_rates() {
        assert_eq!(Rational::parse("30000/1001"), Rational::new(30000, 1001));
        assert_eq!(Rational::parse("50/2"), Some(Rational::integer(25)));
        assert_eq!(Rational::parse("0/0"), None);
        assert_eq!(Rational::parse("25"), Some(Rational::integer(25)));
        assert_eq!(Rational::parse("29.97"), Rational::new(30000, 1001));
        assert_eq!(Rational::parse("-30/1"), None);
    }

    #[test]
    fn normalizes_sign_and_gcd() {
        assert_eq!(Rational::new(60, -2), Some(Rational { num: -30, den: 1 }));
        assert_eq!(Rational::new(1, 0), None);
    }
}
