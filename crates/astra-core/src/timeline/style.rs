//! Aspecto de los clips: encuadre, transformación, opacidad, fundidos, color,
//! efectos, textos y transiciones.
//!
//! Todo lo que se define aquí lo dibujan igual la vista previa (navegador) y la
//! exportación (Rust). Las fórmulas que comparten están duplicadas a propósito
//! en `src/lib/look.ts` y las pruebas de ambos lados usan los mismos valores.

use serde::{Deserialize, Serialize};

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Cómo se encaja el medio en el cuadro del proyecto antes de transformarlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// Entero y centrado, con bandas si la proporción no coincide.
    #[default]
    Contain,
    /// Llena el cuadro recortando lo que sobre.
    Cover,
    /// Llena el cuadro deformando la imagen.
    Stretch,
}

/// Transformación del clip respecto a su encuadre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Transform {
    /// Desplazamiento del centro, en fracciones del ancho y del alto del cuadro.
    pub x: f64,
    pub y: f64,
    /// Escala (1 = tamaño del encuadre).
    pub scale: f64,
    /// Giro en grados, en el sentido de las agujas del reloj.
    pub rotation: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl Default for Transform {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, scale: 1.0, rotation: 0.0, flip_h: false, flip_v: false }
    }
}

impl Transform {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }
}

/// Ajustes de color y efectos sencillos. Valores neutros por defecto.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColorAdjust {
    /// Multiplicador de luminosidad (1 = sin cambio).
    pub brightness: f64,
    /// 1 = sin cambio; < 1 menos contraste.
    pub contrast: f64,
    /// 0 = blanco y negro, 1 = sin cambio, 2 = el doble.
    pub saturation: f64,
    /// Temperatura de −1 (frío) a 1 (cálido).
    pub temperature: f64,
    /// Matiz de −1 (verde) a 1 (magenta).
    pub tint: f64,
    /// Giro de tono en grados.
    pub hue: f64,
    /// Mezcla con el tono sepia, 0–1.
    pub sepia: f64,
    /// Desenfoque gaussiano: desviación en fracción de la altura del cuadro.
    pub blur: f64,
    /// Viñeta: oscurecimiento de los bordes, 0–1.
    pub vignette: f64,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self { brightness: 1.0, contrast: 1.0, saturation: 1.0, temperature: 0.0, tint: 0.0, hue: 0.0, sepia: 0.0, blur: 0.0, vignette: 0.0 }
    }
}

/// Matriz de color 4×5 por filas (R, G, B, A), como `feColorMatrix`, sobre
/// valores sRGB en 0–1. La última columna es el desplazamiento.
pub type ColorMatrix = [[f64; 5]; 4];

const IDENTITY: ColorMatrix = [
    [1.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0, 0.0],
];

/// `b · a` (primero se aplica `a`, después `b`).
fn mul(b: &ColorMatrix, a: &ColorMatrix) -> ColorMatrix {
    let mut out = [[0.0; 5]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for j in 0..5 {
            let mut v = 0.0;
            for k in 0..4 {
                v += b[i][k] * a[k][j];
            }
            if j == 4 {
                v += b[i][4];
            }
            row[j] = v;
        }
    }
    out
}

impl ColorAdjust {
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    /// `true` si hay que tocar los colores (sin contar desenfoque y viñeta).
    pub fn has_color(&self) -> bool {
        let n = Self::default();
        self.brightness != n.brightness
            || self.contrast != n.contrast
            || self.saturation != n.saturation
            || self.temperature != n.temperature
            || self.tint != n.tint
            || self.hue != n.hue
            || self.sepia != n.sepia
    }

    /// Matriz equivalente a todos los ajustes de color, en este orden:
    /// balance de blancos → luminosidad → contraste → saturación → tono → sepia.
    /// Las fórmulas de saturación, tono y sepia son las de la especificación
    /// Filter Effects (las mismas que usa el navegador).
    pub fn matrix(&self) -> ColorMatrix {
        let t = self.temperature.clamp(-1.0, 1.0);
        let g = self.tint.clamp(-1.0, 1.0);
        let wb: ColorMatrix = [
            [1.0 + 0.2 * t, 0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0 - 0.2 * g, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0 - 0.2 * t, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let b = self.brightness.max(0.0);
        let bright: ColorMatrix = [
            [b, 0.0, 0.0, 0.0, 0.0],
            [0.0, b, 0.0, 0.0, 0.0],
            [0.0, 0.0, b, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let c = self.contrast.max(0.0);
        let o = 0.5 * (1.0 - c);
        let contrast: ColorMatrix = [
            [c, 0.0, 0.0, 0.0, o],
            [0.0, c, 0.0, 0.0, o],
            [0.0, 0.0, c, 0.0, o],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let s = self.saturation.max(0.0);
        let sat: ColorMatrix = [
            [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0, 0.0],
            [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0, 0.0],
            [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let (sin, cos) = self.hue.to_radians().sin_cos();
        let hue: ColorMatrix = [
            [0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928, 0.0, 0.0],
            [0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.140, 0.072 - cos * 0.072 - sin * 0.283, 0.0, 0.0],
            [0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let a = self.sepia.clamp(0.0, 1.0);
        let sepia: ColorMatrix = [
            [0.393 + 0.607 * (1.0 - a), 0.769 - 0.769 * (1.0 - a), 0.189 - 0.189 * (1.0 - a), 0.0, 0.0],
            [0.349 - 0.349 * (1.0 - a), 0.686 + 0.314 * (1.0 - a), 0.168 - 0.168 * (1.0 - a), 0.0, 0.0],
            [0.272 - 0.272 * (1.0 - a), 0.534 - 0.534 * (1.0 - a), 0.131 + 0.869 * (1.0 - a), 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let mut m = IDENTITY;
        for step in [&wb, &bright, &contrast, &sat, &hue, &sepia] {
            m = mul(step, &m);
        }
        m
    }
}

/// Forma de la máscara de un clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MaskShape {
    #[default]
    None,
    Rectangle,
    Ellipse,
}

/// Máscara: solo se ve la parte del clip dentro de la forma (o fuera, si se invierte).
/// Las medidas son fracciones del propio clip (antes de transformarlo).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mask {
    pub shape: MaskShape,
    pub cx: f64,
    pub cy: f64,
    pub width: f64,
    pub height: f64,
    /// Borde suavizado, fracción del tamaño (0 = borde duro).
    pub feather: f64,
    pub invert: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self { shape: MaskShape::None, cx: 0.5, cy: 0.5, width: 0.6, height: 0.6, feather: 0.1, invert: false }
    }
}

impl Mask {
    pub fn is_none(&self) -> bool {
        self.shape == MaskShape::None
    }

    /// Opacidad de la máscara en el punto `(u, v)` del clip (0–1 en cada eje).
    pub fn alpha(&self, u: f64, v: f64) -> f64 {
        let f = self.feather.clamp(0.0, 1.0);
        let ramp = |d: f64| -> f64 {
            // d: distancia normalizada (1 = borde de la forma).
            if d <= 1.0 - f {
                1.0
            } else if d >= 1.0 {
                0.0
            } else {
                (1.0 - d) / f
            }
        };
        let hw = (self.width / 2.0).max(1e-6);
        let hh = (self.height / 2.0).max(1e-6);
        let a = match self.shape {
            MaskShape::None => 1.0,
            MaskShape::Ellipse => ramp((((u - self.cx) / hw).powi(2) + ((v - self.cy) / hh).powi(2)).sqrt()),
            MaskShape::Rectangle => ramp(((u - self.cx) / hw).abs()) * ramp(((v - self.cy) / hh).abs()),
        };
        if self.invert && self.shape != MaskShape::None {
            1.0 - a
        } else {
            a
        }
    }
}

/// Animación de entrada o salida de un clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AnimKind {
    #[default]
    None,
    /// Desde/hacia transparente.
    Fade,
    /// Entra o sale deslizándose desde la izquierda, derecha, arriba o abajo.
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    /// Crece desde pequeño (entrada) o se encoge (salida).
    Zoom,
    /// Acercamiento lento durante todo el clip (efecto Ken Burns).
    KenBurns,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Animation {
    pub kind: AnimKind,
    /// Duración en fotogramas.
    pub frames: i64,
}

/// Estado animado de un clip en un fotograma (relativo a su inicio).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimatedState {
    pub opacity: f64,
    pub dx: f64,
    pub dy: f64,
    pub scale: f64,
}

/// Curva suave de 0 a 1 (`ease-out` cúbica).
fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Opacidad y movimiento de las animaciones y fundidos de un clip.
/// `local` es el fotograma dentro del clip (0 = primero) y `duration` su duración.
pub fn animate(local: f64, duration: f64, fade_in: i64, fade_out: i64, anim_in: Animation, anim_out: Animation) -> AnimatedState {
    let mut st = AnimatedState { opacity: 1.0, dx: 0.0, dy: 0.0, scale: 1.0 };
    let pos = local + 0.5; // centro del fotograma
    if fade_in > 0 && pos < fade_in as f64 {
        st.opacity *= (pos / fade_in as f64).clamp(0.0, 1.0);
    }
    if fade_out > 0 && pos > duration - fade_out as f64 {
        st.opacity *= ((duration - pos) / fade_out as f64).clamp(0.0, 1.0);
    }
    let apply = |st: &mut AnimatedState, kind: AnimKind, p: f64| {
        // p = 0 → fuera de cuadro / invisible; 1 → en su sitio.
        let e = ease_out(p);
        match kind {
            AnimKind::None | AnimKind::KenBurns => {}
            AnimKind::Fade => st.opacity *= e,
            AnimKind::SlideLeft => st.dx -= 1.0 - e,
            AnimKind::SlideRight => st.dx += 1.0 - e,
            AnimKind::SlideUp => st.dy -= 1.0 - e,
            AnimKind::SlideDown => st.dy += 1.0 - e,
            AnimKind::Zoom => {
                st.scale *= 0.6 + 0.4 * e;
                st.opacity *= e;
            }
        }
    };
    if anim_in.kind != AnimKind::None && anim_in.frames > 0 && pos < anim_in.frames as f64 {
        apply(&mut st, anim_in.kind, pos / anim_in.frames as f64);
    }
    if anim_out.kind != AnimKind::None && anim_out.frames > 0 && pos > duration - anim_out.frames as f64 {
        apply(&mut st, anim_out.kind, (duration - pos) / anim_out.frames as f64);
    }
    if anim_in.kind == AnimKind::KenBurns || anim_out.kind == AnimKind::KenBurns {
        st.scale *= 1.0 + 0.12 * (pos / duration.max(1.0)).clamp(0.0, 1.0);
    }
    st
}

/// Tipos de transición entre dos clips seguidos de una misma pista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    /// Fundido encadenado.
    Dissolve,
    /// Fundido a negro y desde negro.
    DipToBlack,
    /// Fundido a blanco y desde blanco.
    DipToWhite,
    /// Cortinilla: el clip nuevo aparece barriendo de izquierda a derecha.
    WipeRight,
    WipeLeft,
    WipeUp,
    WipeDown,
    /// El clip nuevo entra empujando al anterior.
    PushLeft,
    PushRight,
    /// El clip nuevo entra deslizándose por encima.
    SlideLeft,
    SlideRight,
    /// El clip nuevo crece desde el centro.
    ZoomIn,
    /// Círculo que se abre desde el centro.
    Iris,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub id: uuid::Uuid,
    /// Clip saliente (termina en el corte) y entrante (empieza en él).
    pub left: uuid::Uuid,
    pub right: uuid::Uuid,
    pub kind: TransitionKind,
    /// Duración total en fotogramas, centrada en el corte.
    pub frames: i64,
}

impl Transition {
    /// Fotogramas antes y después del corte.
    pub fn halves(&self) -> (i64, i64) {
        let before = self.frames / 2;
        (before, self.frames - before)
    }
}

/// Cómo se dibuja cada lado de una transición en un instante `p` (0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionFrame {
    /// Opacidad del clip saliente y del entrante.
    pub out_opacity: f64,
    pub in_opacity: f64,
    /// Desplazamiento en fracciones del cuadro (x, y) de cada clip.
    pub out_offset: (f64, f64),
    pub in_offset: (f64, f64),
    /// Escala del clip entrante.
    pub in_scale: f64,
    /// Parte visible del clip entrante: rectángulo (x0, y0, x1, y1) en fracciones del cuadro.
    pub in_rect: (f64, f64, f64, f64),
    /// Radio de la máscara circular del clip entrante (fracción de la semidiagonal), si la hay.
    pub in_iris: Option<f64>,
    /// Color de fondo intermedio (fundidos a negro o blanco): (color 0–1, opacidad).
    pub dip: Option<(f64, f64)>,
}

pub fn transition_frame(kind: TransitionKind, p: f64) -> TransitionFrame {
    let p = p.clamp(0.0, 1.0);
    let mut f = TransitionFrame {
        out_opacity: 1.0,
        in_opacity: 1.0,
        out_offset: (0.0, 0.0),
        in_offset: (0.0, 0.0),
        in_scale: 1.0,
        in_rect: (0.0, 0.0, 1.0, 1.0),
        in_iris: None,
        dip: None,
    };
    let e = ease_out(p);
    match kind {
        TransitionKind::Dissolve => f.in_opacity = p,
        TransitionKind::DipToBlack | TransitionKind::DipToWhite => {
            let c = if kind == TransitionKind::DipToWhite { 1.0 } else { 0.0 };
            if p < 0.5 {
                f.in_opacity = 0.0;
                f.dip = Some((c, p * 2.0));
            } else {
                f.out_opacity = 0.0;
                f.dip = Some((c, 1.0));
                f.in_opacity = (p - 0.5) * 2.0;
            }
        }
        TransitionKind::WipeRight => f.in_rect = (0.0, 0.0, p, 1.0),
        TransitionKind::WipeLeft => f.in_rect = (1.0 - p, 0.0, 1.0, 1.0),
        TransitionKind::WipeDown => f.in_rect = (0.0, 0.0, 1.0, p),
        TransitionKind::WipeUp => f.in_rect = (0.0, 1.0 - p, 1.0, 1.0),
        TransitionKind::PushLeft => {
            f.out_offset = (-e, 0.0);
            f.in_offset = (1.0 - e, 0.0);
        }
        TransitionKind::PushRight => {
            f.out_offset = (e, 0.0);
            f.in_offset = (e - 1.0, 0.0);
        }
        TransitionKind::SlideLeft => f.in_offset = (1.0 - e, 0.0),
        TransitionKind::SlideRight => f.in_offset = (e - 1.0, 0.0),
        TransitionKind::ZoomIn => {
            f.in_scale = 0.3 + 0.7 * e;
            f.in_opacity = e;
        }
        TransitionKind::Iris => f.in_iris = Some(p),
    }
    f
}

/// Alineación horizontal de un texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Contenido y estilo de un clip de texto (título, rótulo, subtítulo).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextSpec {
    pub content: String,
    /// Familia tipográfica (una de las incluidas en la aplicación).
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    /// Tamaño en fracción de la altura del cuadro.
    pub size: f64,
    /// `#rrggbb`.
    pub color: String,
    pub align: TextAlign,
    /// Interlineado (multiplicador del tamaño).
    pub line_height: f64,
    /// Espaciado entre letras en fracción del tamaño.
    pub letter_spacing: f64,
    /// Contorno: grosor en fracción del tamaño (0 = sin contorno).
    pub outline: f64,
    pub outline_color: String,
    /// Sombra paralela.
    pub shadow: bool,
    pub shadow_color: String,
    /// Caja de fondo detrás del texto.
    pub background: bool,
    pub background_color: String,
    /// Opacidad de la caja de fondo, 0–1.
    pub background_opacity: f64,
}

impl Default for TextSpec {
    fn default() -> Self {
        Self {
            content: "Tu título".into(),
            font: "Inter".into(),
            bold: true,
            italic: false,
            size: 0.09,
            color: "#ffffff".into(),
            align: TextAlign::Center,
            line_height: 1.15,
            letter_spacing: 0.0,
            outline: 0.0,
            outline_color: "#000000".into(),
            shadow: true,
            shadow_color: "#000000".into(),
            background: false,
            background_color: "#000000".into(),
            background_opacity: 0.6,
        }
    }
}

/// Aspecto completo de un clip visual (todo con valores neutros por defecto).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    #[serde(skip_serializing_if = "is_default")]
    pub fit: Fit,
    #[serde(skip_serializing_if = "Transform::is_identity")]
    pub transform: Transform,
    #[serde(skip_serializing_if = "is_one")]
    pub opacity: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub fade_in: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub fade_out: i64,
    #[serde(skip_serializing_if = "ColorAdjust::is_neutral")]
    pub color: ColorAdjust,
    #[serde(skip_serializing_if = "is_default")]
    pub anim_in: Animation,
    #[serde(skip_serializing_if = "is_default")]
    pub anim_out: Animation,
    #[serde(skip_serializing_if = "Mask::is_none")]
    pub mask: Mask,
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

impl Default for Look {
    fn default() -> Self {
        Self {
            fit: Fit::default(),
            transform: Transform::default(),
            opacity: 1.0,
            fade_in: 0,
            fade_out: 0,
            color: ColorAdjust::default(),
            anim_in: Animation::default(),
            anim_out: Animation::default(),
            mask: Mask::default(),
        }
    }
}

impl Look {
    pub fn neutral() -> Self {
        Self::default()
    }

    pub fn is_neutral(&self) -> bool {
        *self == Self::neutral()
    }

    pub fn validate(&self) -> std::result::Result<(), String> {
        let t = &self.transform;
        if !(0.01..=20.0).contains(&t.scale) || !t.x.is_finite() || !t.y.is_finite() || !t.rotation.is_finite() {
            return Err("Transformación no válida (escala entre 1 % y 2000 %).".into());
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err("La opacidad debe estar entre 0 y 100 %.".into());
        }
        if self.fade_in < 0 || self.fade_out < 0 || self.anim_in.frames < 0 || self.anim_out.frames < 0 {
            return Err("Las duraciones de fundidos y animaciones no pueden ser negativas.".into());
        }
        let c = &self.color;
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        let m = &self.mask;
        if !(ok(m.cx, -1.0, 2.0) && ok(m.cy, -1.0, 2.0) && ok(m.width, 0.0, 3.0) && ok(m.height, 0.0, 3.0) && ok(m.feather, 0.0, 1.0)) {
            return Err("La máscara está fuera de rango.".into());
        }
        if !(ok(c.brightness, 0.0, 3.0)
            && ok(c.contrast, 0.0, 3.0)
            && ok(c.saturation, 0.0, 3.0)
            && ok(c.temperature, -1.0, 1.0)
            && ok(c.tint, -1.0, 1.0)
            && ok(c.hue, -180.0, 180.0)
            && ok(c.sepia, 0.0, 1.0)
            && ok(c.blur, 0.0, 0.1)
            && ok(c.vignette, 0.0, 1.0))
        {
            return Err("Un ajuste de color está fuera de rango.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &ColorMatrix, rgb: [f64; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (i, o) in out.iter_mut().enumerate() {
            *o = m[i][0] * rgb[0] + m[i][1] * rgb[1] + m[i][2] * rgb[2] + m[i][4];
        }
        out
    }

    #[test]
    fn neutral_matrix_is_identity() {
        let m = ColorAdjust::default().matrix();
        for (i, row) in m.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let expect = if i == j { 1.0 } else { 0.0 };
                assert!((v - expect).abs() < 1e-9, "[{i}][{j}] = {v}");
            }
        }
    }

    #[test]
    fn matrix_matches_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let m = ColorAdjust { saturation: 0.0, ..Default::default() }.matrix();
        let g = apply(&m, [1.0, 0.0, 0.0]);
        assert!((g[0] - 0.213).abs() < 1e-9 && (g[1] - 0.213).abs() < 1e-9);
        let m = ColorAdjust { contrast: 0.5, brightness: 1.2, ..Default::default() }.matrix();
        let v = apply(&m, [0.5, 0.25, 1.0]);
        assert!((v[0] - 0.55).abs() < 1e-9 && (v[1] - 0.4).abs() < 1e-9 && (v[2] - 0.85).abs() < 1e-9, "{v:?}");
        let m = ColorAdjust { temperature: 1.0, ..Default::default() }.matrix();
        let v = apply(&m, [0.5, 0.5, 0.5]);
        assert!((v[0] - 0.6).abs() < 1e-9 && (v[2] - 0.4).abs() < 1e-9);
    }

    #[test]
    fn fades_and_animations() {
        let n = Animation::default();
        let s = animate(0.0, 30.0, 10, 0, n, n);
        assert!((s.opacity - 0.05).abs() < 1e-9);
        let s = animate(29.0, 30.0, 0, 10, n, n);
        assert!((s.opacity - 0.05).abs() < 1e-9);
        let slide = Animation { kind: AnimKind::SlideLeft, frames: 10 };
        let s = animate(0.0, 30.0, 0, 0, slide, n);
        assert!(s.dx < -0.8);
        let s = animate(15.0, 30.0, 0, 0, slide, n);
        assert_eq!(s.dx, 0.0);
    }

    #[test]
    fn transitions_cover_both_ends() {
        let start = transition_frame(TransitionKind::Dissolve, 0.0);
        let end = transition_frame(TransitionKind::Dissolve, 1.0);
        assert_eq!((start.in_opacity, end.in_opacity), (0.0, 1.0));
        let mid = transition_frame(TransitionKind::DipToBlack, 0.5);
        assert_eq!(mid.out_opacity, 0.0);
        assert_eq!(mid.dip, Some((0.0, 1.0)));
        let w = transition_frame(TransitionKind::WipeRight, 0.25);
        assert_eq!(w.in_rect, (0.0, 0.0, 0.25, 1.0));
    }

    #[test]
    fn masks_match_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let e = Mask { shape: MaskShape::Ellipse, cx: 0.5, cy: 0.5, width: 0.5, height: 0.5, feather: 0.2, invert: false };
        assert_eq!(e.alpha(0.5, 0.5), 1.0);
        assert!((e.alpha(0.7, 0.5) - 1.0).abs() < 1e-9, "dentro de la parte sólida (d = 0,8)");
        assert!((e.alpha(0.725, 0.5) - 0.5).abs() < 1e-9, "a mitad del suavizado (d = 0,9)");
        assert_eq!(e.alpha(0.9, 0.5), 0.0);
        let r = Mask { shape: MaskShape::Rectangle, feather: 0.0, invert: true, ..e };
        assert_eq!(r.alpha(0.5, 0.5), 0.0);
        assert_eq!(r.alpha(0.1, 0.1), 1.0);
    }

    #[test]
    fn look_serializes_compactly_and_round_trips() {
        let l = Look::neutral();
        assert_eq!(serde_json::to_string(&l).unwrap(), "{}");
        let back: Look = serde_json::from_str("{}").unwrap();
        assert_eq!(back, l);
        let mut l2 = Look::neutral();
        l2.transform.scale = 1.5;
        l2.color.saturation = 0.0;
        let json = serde_json::to_string(&l2).unwrap();
        assert_eq!(serde_json::from_str::<Look>(&json).unwrap(), l2);
    }
}
