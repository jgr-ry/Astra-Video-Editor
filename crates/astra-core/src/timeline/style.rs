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
    /// Ruedas de color (sombras, medios tonos y luces), después de los ajustes.
    #[serde(skip_serializing_if = "ColorWheels::is_neutral")]
    pub wheels: ColorWheels,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self { brightness: 1.0, contrast: 1.0, saturation: 1.0, temperature: 0.0, tint: 0.0, hue: 0.0, sepia: 0.0, blur: 0.0, vignette: 0.0, wheels: ColorWheels::default() }
    }
}

/// Ruedas de color por canal (R, G, B), como las de los programas de etalonaje:
/// `salida = (ganancia · (entrada + elevación · (1 − entrada)))^(1 / gamma)`.
/// La elevación aclara u oscurece sobre todo las sombras, la gamma los medios tonos y
/// la ganancia las luces. Es una recta y una potencia por canal, lo mismo que dos
/// `feComponentTransfer` (lineal y gamma) en la vista previa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColorWheels {
    pub lift: [f64; 3],
    pub gamma: [f64; 3],
    pub gain: [f64; 3],
}

impl Default for ColorWheels {
    fn default() -> Self {
        Self { lift: [0.0; 3], gamma: [1.0; 3], gain: [1.0; 3] }
    }
}

impl ColorWheels {
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    /// Pendiente, ordenada y exponente del canal `c` (0 = R, 1 = G, 2 = B).
    pub fn transfer(&self, c: usize) -> (f64, f64, f64) {
        let lift = self.lift[c].clamp(-1.0, 1.0);
        let gain = self.gain[c].clamp(0.0, 4.0);
        let gamma = self.gamma[c].clamp(0.2, 5.0);
        (gain * (1.0 - lift), gain * lift, 1.0 / gamma)
    }

    /// Valor de salida (0–1) del canal `c` para una entrada en 0–1, con los recortes a
    /// 0–1 que hace el navegador entre un paso del filtro y el siguiente.
    pub fn apply(&self, c: usize, v: f64) -> f64 {
        let (slope, intercept, exponent) = self.transfer(c);
        (slope * v + intercept).clamp(0.0, 1.0).powf(exponent)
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

    /// `true` si hay que tocar los colores con la matriz (sin contar desenfoque, viñeta
    /// ni ruedas de color).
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

/// Recorte de los bordes del clip (fracciones de su ancho y alto). Lo recortado
/// se vuelve transparente; el clip conserva su tamaño y su posición.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Crop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Crop {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// El mismo recorte visto en la imagen ya volteada.
    pub fn flipped(self, h: bool, v: bool) -> Self {
        let mut c = self;
        if h {
            std::mem::swap(&mut c.left, &mut c.right);
        }
        if v {
            std::mem::swap(&mut c.top, &mut c.bottom);
        }
        c
    }
}

impl Mask {
    /// La misma máscara vista en la imagen ya volteada.
    pub fn flipped(self, h: bool, v: bool) -> Self {
        let mut m = self;
        if h {
            m.cx = 1.0 - m.cx;
        }
        if v {
            m.cy = 1.0 - m.cy;
        }
        m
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
    /// Gira media vuelta mientras crece y aparece.
    Rotate,
    /// Crece desde pequeño pasándose un poco y vuelve (rebote).
    Bounce,
    /// Aparece desde desenfocado.
    BlurIn,
    /// Se balancea como un péndulo hasta quedarse quieto.
    Swing,
    /// Cae desde arriba y rebota al llegar.
    Drop,
    /// Entra desde la izquierda con desenfoque de movimiento.
    SwipeIn,
    /// Llega estirado en horizontal y recupera su forma.
    StretchIn,
    /// Se despliega como una tarjeta que se voltea.
    Flip,
    /// Remolino: una vuelta entera mientras crece desde el centro.
    Spiral,
    /// Tiembla hasta quedarse quieto.
    Shake,
    /// Fallo digital: separación de colores y saltos que se calman.
    Glitch,
}

impl AnimKind {
    /// La animación procesa la imagen en cada fotograma (desenfoques o separación de colores).
    pub fn processes_image(self) -> bool {
        matches!(self, AnimKind::BlurIn | AnimKind::SwipeIn | AnimKind::Glitch)
    }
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
    /// Giro añadido, en grados.
    pub rotation: f64,
    /// Desenfoque añadido, en fracción de la altura del cuadro.
    pub blur: f64,
    /// Desenfoque de movimiento en horizontal y en vertical.
    pub motion_blur: (f64, f64),
    /// Escala añadida en horizontal y en vertical.
    pub stretch: (f64, f64),
    /// Separación de colores, en fracción del ancho del cuadro.
    pub rgb_split: f64,
}

/// Caída con botes al llegar («bounce out»).
fn ease_out_bounce(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let (n1, d1) = (7.5625, 2.75);
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        let t = t - 1.5 / d1;
        n1 * t * t + 0.75
    } else if t < 2.5 / d1 {
        let t = t - 2.25 / d1;
        n1 * t * t + 0.9375
    } else {
        let t = t - 2.625 / d1;
        n1 * t * t + 0.984375
    }
}

/// Curva suave de 0 a 1 (`ease-out` cúbica).
fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Opacidad y movimiento de las animaciones y fundidos de un clip.
/// `local` es el fotograma dentro del clip (0 = primero) y `duration` su duración.
pub fn animate(local: f64, duration: f64, fade_in: i64, fade_out: i64, anim_in: Animation, anim_out: Animation) -> AnimatedState {
    let mut st = AnimatedState { opacity: 1.0, dx: 0.0, dy: 0.0, scale: 1.0, rotation: 0.0, blur: 0.0, motion_blur: (0.0, 0.0), stretch: (1.0, 1.0), rgb_split: 0.0 };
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
            AnimKind::Rotate => {
                st.rotation -= 180.0 * (1.0 - e);
                st.scale *= 0.5 + 0.5 * e;
                st.opacity *= e;
            }
            AnimKind::Bounce => {
                st.scale *= 0.3 + 0.7 * ease_out_back(p);
                st.opacity *= (3.0 * p).min(1.0);
            }
            AnimKind::BlurIn => {
                st.blur = st.blur.hypot(0.04 * (1.0 - e));
                st.opacity *= e;
            }
            AnimKind::Swing => {
                st.rotation += 20.0 * (1.0 - p).powi(2) * (3.0 * std::f64::consts::PI * p).cos();
                st.opacity *= (3.0 * p).min(1.0);
            }
            AnimKind::Drop => st.dy -= 1.0 - ease_out_bounce(p),
            AnimKind::SwipeIn => {
                st.dx -= 1.0 - e;
                st.motion_blur.0 = st.motion_blur.0.hypot(0.08 * (1.0 - e));
            }
            AnimKind::StretchIn => {
                st.stretch.0 *= 1.0 + 1.5 * (1.0 - e);
                st.opacity *= e;
            }
            AnimKind::Flip => {
                st.stretch.0 *= (std::f64::consts::FRAC_PI_2 * p.clamp(0.0, 1.0)).sin();
                st.opacity *= (4.0 * p).min(1.0);
            }
            AnimKind::Spiral => {
                st.rotation -= 360.0 * (1.0 - e);
                st.scale *= e.max(0.01);
                st.opacity *= e;
            }
            AnimKind::Shake => {
                let q = (1.0 - p).clamp(0.0, 1.0);
                st.dx += 0.04 * q * jitter(p, 1.0);
                st.dy += 0.03 * q * jitter(p, 3.7);
                st.opacity *= (3.0 * p).min(1.0);
            }
            AnimKind::Glitch => {
                let q = (1.0 - p).clamp(0.0, 1.0);
                st.dx += 0.03 * q * jitter(p, 0.0);
                st.rgb_split += 0.03 * q;
                st.opacity *= (4.0 * p).min(1.0);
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
    /// Fundido con desenfoque: el saliente se desenfoca y el entrante se enfoca.
    BlurDissolve,
    /// El saliente se acerca y el entrante llega desde muy cerca, con desenfoque.
    CrossZoom,
    /// El entrante gira y crece desde el centro.
    Spin,
    /// Barrido rápido con desenfoque de movimiento.
    WhipLeft,
    WhipRight,
    /// Empujar en vertical.
    PushUp,
    PushDown,
    /// El entrante llega desde abajo o desde arriba.
    SlideUp,
    SlideDown,
    /// El entrante llega desde grande hasta su tamaño.
    ZoomOut,
    /// Persianas horizontales (bandas que se abren de arriba abajo) y verticales.
    BlindsH,
    BlindsV,
    /// Barrido como la aguja de un reloj.
    ClockWipe,
    /// Rombo que se abre desde el centro.
    Diamond,
    /// Se abre desde el centro hacia los lados (horizontal) o hacia arriba y abajo.
    DoorsOpenH,
    DoorsOpenV,
    /// Rectángulo que crece desde el centro.
    BoxIn,
    /// Cortinilla en diagonal desde la esquina superior izquierda.
    WipeDiagonal,
    /// Destello blanco en el corte.
    Flash,
    /// Barrido empujando con desenfoque de movimiento en la dirección del barrido.
    SwipeLeft,
    SwipeRight,
    SwipeUp,
    SwipeDown,
    /// Fallo digital: sacudidas, separación de colores y corte en el centro.
    Glitch,
    /// Fundido con separación de los canales de color (aberración cromática).
    RgbSplit,
    /// Sacudida de cámara que crece hasta el corte y se calma después.
    Shake,
    /// Fuga de luz: manchas de luz cálida que cruzan el cuadro mientras se funde.
    LightLeak,
    /// Quemado de película: una luz naranja que lo cubre todo desde una esquina.
    FilmBurn,
    /// El entrante llega desde abajo o desde la derecha con un pequeño rebote.
    BounceUp,
    BounceLeft,
    /// El saliente se estira hacia los lados y el entrante vuelve a su forma.
    Stretch,
    /// Volteo como una tarjeta, en horizontal o en vertical.
    FlipH,
    FlipV,
    /// Zoom con giro y desenfoque.
    ZoomSpin,
    /// Barras verticales que entran alternando desde arriba y desde abajo.
    Bars,
    /// Zoom de impacto en el corte.
    PunchZoom,
    /// Formas que crecen desde el centro (sin deformarse con el formato del cuadro).
    Star,
    Heart,
    Hexagon,
    Cross,
    /// Cortinillas con el borde difuminado.
    SoftWipeRight,
    SoftWipeLeft,
    SoftWipeUp,
    SoftWipeDown,
    SoftWipeDiagonal,
    /// Iris con el borde difuminado.
    SoftIris,
}

impl TransitionKind {
    /// Todas las transiciones (para pruebas y catálogos).
    pub const ALL: [TransitionKind; 59] = [
        Self::Dissolve,
        Self::DipToBlack,
        Self::DipToWhite,
        Self::WipeRight,
        Self::WipeLeft,
        Self::WipeUp,
        Self::WipeDown,
        Self::PushLeft,
        Self::PushRight,
        Self::SlideLeft,
        Self::SlideRight,
        Self::ZoomIn,
        Self::Iris,
        Self::BlurDissolve,
        Self::CrossZoom,
        Self::Spin,
        Self::WhipLeft,
        Self::WhipRight,
        Self::PushUp,
        Self::PushDown,
        Self::SlideUp,
        Self::SlideDown,
        Self::ZoomOut,
        Self::BlindsH,
        Self::BlindsV,
        Self::ClockWipe,
        Self::Diamond,
        Self::DoorsOpenH,
        Self::DoorsOpenV,
        Self::BoxIn,
        Self::WipeDiagonal,
        Self::Flash,
        Self::SwipeLeft,
        Self::SwipeRight,
        Self::SwipeUp,
        Self::SwipeDown,
        Self::Glitch,
        Self::RgbSplit,
        Self::Shake,
        Self::LightLeak,
        Self::FilmBurn,
        Self::BounceUp,
        Self::BounceLeft,
        Self::Stretch,
        Self::FlipH,
        Self::FlipV,
        Self::ZoomSpin,
        Self::Bars,
        Self::PunchZoom,
        Self::Star,
        Self::Heart,
        Self::Hexagon,
        Self::Cross,
        Self::SoftWipeRight,
        Self::SoftWipeLeft,
        Self::SoftWipeUp,
        Self::SoftWipeDown,
        Self::SoftWipeDiagonal,
        Self::SoftIris,
    ];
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

/// Polígono en fracciones del cuadro (x, y).
pub type Polygon = Vec<(f64, f64)>;

/// Cómo se dibuja cada lado de una transición en un instante `p` (0–1).
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionFrame {
    /// Opacidad del clip saliente y del entrante.
    pub out_opacity: f64,
    pub in_opacity: f64,
    /// Desplazamiento en fracciones del cuadro (x, y) de cada clip.
    pub out_offset: (f64, f64),
    pub in_offset: (f64, f64),
    /// Escala de cada clip (se multiplica por la suya).
    pub out_scale: f64,
    pub in_scale: f64,
    /// Giro añadido de cada clip, en grados (sentido horario).
    pub out_rotation: f64,
    pub in_rotation: f64,
    /// Desenfoque añadido de cada clip, en fracción de la altura del cuadro.
    pub out_blur: f64,
    pub in_blur: f64,
    /// Parte visible del clip entrante: rectángulo (x0, y0, x1, y1) en fracciones del cuadro.
    pub in_rect: (f64, f64, f64, f64),
    /// Radio de la máscara circular del clip entrante (fracción de la semidiagonal), si la hay.
    pub in_iris: Option<f64>,
    /// Parte visible del clip entrante como unión de polígonos (`Some(vec![])` = nada).
    pub in_polys: Option<Vec<Polygon>>,
    /// Borde suave del clip entrante (cortinillas e iris con degradado).
    pub in_soft: Option<SoftEdge>,
    /// Color de fondo intermedio sobre el saliente (fundidos a negro o blanco): (color 0–1, opacidad).
    pub dip: Option<(f64, f64)>,
    /// Destello sobre el entrante: (color 0–1, opacidad).
    pub flash: Option<(f64, f64)>,
    /// Escala añadida en horizontal y en vertical (estirar, aplastar, voltear).
    pub out_stretch: (f64, f64),
    pub in_stretch: (f64, f64),
    /// Desenfoque de movimiento (solo en horizontal y en vertical), en fracción de la altura.
    pub out_motion_blur: (f64, f64),
    pub in_motion_blur: (f64, f64),
    /// Separación de los canales de color: el rojo se desplaza a la izquierda y el
    /// azul a la derecha, en fracción del ancho del cuadro.
    pub out_rgb_split: f64,
    pub in_rgb_split: f64,
    /// Luces que se suman encima (fusión «trama»), sobre el entrante.
    pub glows: Vec<Glow>,
}

/// Mancha de luz redonda que se desvanece hacia fuera (como un `radial-gradient`
/// de CSS de un color a transparente), fusionada en modo trama.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    /// Color (0–1).
    pub color: (f64, f64, f64),
    /// Opacidad en el centro (0–1).
    pub alpha: f64,
    /// Centro, en fracciones del cuadro.
    pub cx: f64,
    pub cy: f64,
    /// Radio, en fracción de la altura del cuadro.
    pub radius: f64,
}

impl Glow {
    /// Opacidad a una distancia `d` del centro (en las mismas unidades que el radio).
    pub fn alpha_at(&self, d: f64) -> f64 {
        if self.radius <= 0.0 {
            return 0.0;
        }
        (self.alpha * (1.0 - d / self.radius)).clamp(0.0, 1.0)
    }
}

impl TransitionFrame {
    /// Algún lado necesita procesar la imagen (desenfoques o separación de colores).
    pub fn processes_image(&self) -> bool {
        self.out_blur > 0.0
            || self.in_blur > 0.0
            || self.out_motion_blur != (0.0, 0.0)
            || self.in_motion_blur != (0.0, 0.0)
            || self.out_rgb_split != 0.0
            || self.in_rgb_split != 0.0
    }
}

/// Rebote al llegar («back out»): se pasa un poco y vuelve.
fn ease_out_back(t: f64) -> f64 {
    // Extremos exactos (la fórmula deja restos de coma flotante).
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Temblor determinista (el mismo en la vista previa y en la exportación), entre −1 y 1.
fn jitter(p: f64, seed: f64) -> f64 {
    ((p * 97.0 + seed).sin() * (p * 41.0 + seed * 1.7).cos()).clamp(-1.0, 1.0)
}

/// Número de barras de la transición «Barras».
pub const BARS: usize = 6;

/// Curva suave de entrada y salida (cúbica).
fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Transición suave de 0 a 1 entre `a` y `b`.
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Número de bandas de las persianas.
pub const BLINDS: usize = 8;

/// Borde suave: la opacidad del clip entrante baja en rampa a lo largo de un degradado
/// (lo mismo que una máscara CSS `linear-gradient` o `radial-gradient` en la vista previa).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoftEdge {
    /// Degradado recto con el ángulo de CSS (0° hacia arriba, en el sentido del reloj):
    /// opaco hasta `from` y transparente desde `to`, en fracciones de la línea del
    /// degradado (que va de una esquina a la opuesta, como en CSS).
    Linear { angle: f64, from: f64, to: f64 },
    /// Círculo desde el centro, en fracciones de la media diagonal del cuadro.
    Radial { from: f64, to: f64 },
}

impl SoftEdge {
    /// Opacidad en el punto (x, y) de un cuadro de `w`×`h` (las mismas unidades).
    pub fn alpha(&self, x: f64, y: f64, w: f64, h: f64) -> f64 {
        let ramp = |t: f64, from: f64, to: f64| {
            if t <= from {
                1.0
            } else if t >= to {
                0.0
            } else {
                (to - t) / (to - from)
            }
        };
        match *self {
            SoftEdge::Linear { angle, from, to } => {
                let (s, c) = angle.to_radians().sin_cos();
                let len = (w * s).abs() + (h * c).abs();
                let t = ((x - w / 2.0) * s - (y - h / 2.0) * c) / len.max(1e-9) + 0.5;
                ramp(t, from, to)
            }
            SoftEdge::Radial { from, to } => ramp((x - w / 2.0).hypot(y - h / 2.0) / (w.hypot(h) / 2.0).max(1e-9), from, to),
        }
    }
}

/// Anchura del borde de las transiciones suaves (fracción del recorrido).
pub const SOFT_WIDTH: f64 = 0.3;

/// Contorno de una forma en unidades de alto, centrado en el origen (y hacia abajo), y
/// su radio mínimo (la distancia del centro al borde más cercano), para saber cuánto
/// tiene que crecer hasta cubrir el cuadro.
pub fn shape_outline(kind: TransitionKind) -> (Vec<(f64, f64)>, f64) {
    use std::f64::consts::PI;
    match kind {
        TransitionKind::Star => {
            let inner = 0.45;
            let pts = (0..10)
                .map(|i| {
                    let a = -PI / 2.0 + PI * i as f64 / 5.0;
                    let r = if i % 2 == 0 { 1.0 } else { inner };
                    (a.cos() * r, a.sin() * r)
                })
                .collect();
            (pts, inner)
        }
        TransitionKind::Heart => {
            let n = 48;
            let pts = (0..n)
                .map(|i| {
                    let t = 2.0 * PI * i as f64 / n as f64;
                    let x = 16.0 * t.sin().powi(3) / 17.0;
                    let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()) / 17.0;
                    (x, y - 0.2)
                })
                .collect();
            (pts, 0.49)
        }
        TransitionKind::Hexagon => ((0..6).map(|i| ((PI * i as f64 / 3.0).cos(), (PI * i as f64 / 3.0).sin())).collect(), (PI / 6.0).cos()),
        _ => {
            let w = 0.19;
            let pts = vec![(w, -1.0), (w, -w), (1.0, -w), (1.0, w), (w, w), (w, 1.0), (-w, 1.0), (-w, w), (-1.0, w), (-1.0, -w), (-w, -w), (-w, -1.0)];
            (pts, 0.2687)
        }
    }
}

/// Fotograma de una transición. `aspect` es ancho / alto del cuadro (algunas
/// formas, como el reloj, giran en píxeles y no en fracciones).
pub fn transition_frame(kind: TransitionKind, p: f64, aspect: f64) -> TransitionFrame {
    use std::f64::consts::PI;
    let p = p.clamp(0.0, 1.0);
    let mut f = TransitionFrame {
        out_opacity: 1.0,
        in_opacity: 1.0,
        out_offset: (0.0, 0.0),
        in_offset: (0.0, 0.0),
        out_scale: 1.0,
        in_scale: 1.0,
        out_rotation: 0.0,
        in_rotation: 0.0,
        out_blur: 0.0,
        in_blur: 0.0,
        in_rect: (0.0, 0.0, 1.0, 1.0),
        in_iris: None,
        in_polys: None,
        in_soft: None,
        dip: None,
        flash: None,
        out_stretch: (1.0, 1.0),
        in_stretch: (1.0, 1.0),
        out_motion_blur: (0.0, 0.0),
        in_motion_blur: (0.0, 0.0),
        out_rgb_split: 0.0,
        in_rgb_split: 0.0,
        glows: Vec::new(),
    };
    let e = ease_out(p);
    // Sube hasta el centro de la transición y baja después (0 en los extremos).
    let env = 1.0 - (2.0 * p - 1.0).abs();
    // Corte seco en el centro.
    let cut = if p >= 0.5 { 1.0 } else { 0.0 };
    let io = ease_in_out(p);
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
        TransitionKind::PushUp => {
            f.out_offset = (0.0, -e);
            f.in_offset = (0.0, 1.0 - e);
        }
        TransitionKind::PushDown => {
            f.out_offset = (0.0, e);
            f.in_offset = (0.0, e - 1.0);
        }
        TransitionKind::SlideLeft => f.in_offset = (1.0 - e, 0.0),
        TransitionKind::SlideRight => f.in_offset = (e - 1.0, 0.0),
        TransitionKind::SlideUp => f.in_offset = (0.0, 1.0 - e),
        TransitionKind::SlideDown => f.in_offset = (0.0, e - 1.0),
        TransitionKind::ZoomIn => {
            f.in_scale = 0.3 + 0.7 * e;
            f.in_opacity = e;
        }
        TransitionKind::ZoomOut => {
            f.in_scale = 1.6 - 0.6 * e;
            f.in_opacity = e;
        }
        TransitionKind::Iris => f.in_iris = Some(p),
        TransitionKind::BlurDissolve => {
            f.in_opacity = p;
            f.out_blur = 0.025 * p;
            f.in_blur = 0.025 * (1.0 - p);
        }
        TransitionKind::CrossZoom => {
            f.out_scale = 1.0 + io;
            f.out_blur = 0.03 * io;
            f.in_scale = 2.0 - io;
            f.in_blur = 0.03 * (1.0 - io);
            f.in_opacity = smoothstep(0.35, 0.65, p);
        }
        TransitionKind::Spin => {
            f.in_scale = 0.05 + 0.95 * e;
            f.in_rotation = -270.0 * (1.0 - e);
            f.in_opacity = (p * 3.0).min(1.0);
        }
        TransitionKind::WhipLeft | TransitionKind::WhipRight => {
            let d = if kind == TransitionKind::WhipLeft { 1.0 } else { -1.0 };
            // Máximo a mitad de camino y exactamente cero en los extremos.
            let blur = 0.16 * p * (1.0 - p);
            f.out_offset = (-d * io, 0.0);
            f.in_offset = (d * (1.0 - io), 0.0);
            f.out_blur = blur;
            f.in_blur = blur;
        }
        TransitionKind::BlindsH | TransitionKind::BlindsV => {
            let n = BLINDS as f64;
            f.in_polys = Some(
                (0..BLINDS)
                    .map(|i| {
                        let a = i as f64 / n;
                        let b = a + p / n;
                        if kind == TransitionKind::BlindsH {
                            vec![(0.0, a), (1.0, a), (1.0, b), (0.0, b)]
                        } else {
                            vec![(a, 0.0), (b, 0.0), (b, 1.0), (a, 1.0)]
                        }
                    })
                    .collect(),
            );
        }
        TransitionKind::ClockWipe => {
            if p < 1.0 {
                let aspect = aspect.max(0.01);
                // Radio en unidades de altura que cubre todo el cuadro.
                let r = (aspect * aspect + 1.0).sqrt();
                let sweep = 2.0 * PI * p;
                let steps = ((sweep / (PI / 30.0)).ceil() as usize).max(1);
                let mut poly = vec![(0.5, 0.5)];
                for i in 0..=steps {
                    let a = -PI / 2.0 + sweep * i as f64 / steps as f64;
                    poly.push((0.5 + a.cos() * r / aspect, 0.5 + a.sin() * r));
                }
                f.in_polys = Some(if p > 0.0 { vec![poly] } else { vec![] });
            }
        }
        TransitionKind::Diamond => {
            f.in_polys = Some(vec![vec![(0.5, 0.5 - p), (0.5 + p, 0.5), (0.5, 0.5 + p), (0.5 - p, 0.5)]]);
        }
        TransitionKind::DoorsOpenH => f.in_rect = (0.5 - p / 2.0, 0.0, 0.5 + p / 2.0, 1.0),
        TransitionKind::DoorsOpenV => f.in_rect = (0.0, 0.5 - p / 2.0, 1.0, 0.5 + p / 2.0),
        TransitionKind::BoxIn => f.in_rect = (0.5 - p / 2.0, 0.5 - p / 2.0, 0.5 + p / 2.0, 0.5 + p / 2.0),
        TransitionKind::WipeDiagonal => {
            f.in_polys = Some(vec![vec![(0.0, 0.0), (2.0 * p, 0.0), (0.0, 2.0 * p)]]);
        }
        TransitionKind::Flash => {
            f.in_opacity = smoothstep(0.45, 0.55, p);
            f.flash = Some((1.0, (1.0 - (2.0 * p - 1.0).abs()).max(0.0)));
        }
        TransitionKind::SwipeLeft | TransitionKind::SwipeRight | TransitionKind::SwipeUp | TransitionKind::SwipeDown => {
            let mb = 0.1 * 4.0 * p * (1.0 - p);
            let (dir, blur) = match kind {
                TransitionKind::SwipeLeft => ((-1.0, 0.0), (mb, 0.0)),
                TransitionKind::SwipeRight => ((1.0, 0.0), (mb, 0.0)),
                TransitionKind::SwipeUp => ((0.0, -1.0), (0.0, mb)),
                _ => ((0.0, 1.0), (0.0, mb)),
            };
            f.out_offset = (dir.0 * io, dir.1 * io);
            f.in_offset = (-dir.0 * (1.0 - io), -dir.1 * (1.0 - io));
            f.out_motion_blur = blur;
            f.in_motion_blur = blur;
        }
        TransitionKind::Glitch => {
            let (jx, jy, js) = (jitter(p, 0.0), jitter(p, 2.3), jitter(p, 5.1));
            let off = (0.04 * env * jx, 0.015 * env * jy);
            let stretch = (1.0 + 0.06 * env * js, 1.0);
            f.out_offset = off;
            f.in_offset = off;
            f.out_stretch = stretch;
            f.in_stretch = stretch;
            f.out_rgb_split = 0.025 * env;
            f.in_rgb_split = 0.025 * env;
            f.out_opacity = 1.0 - cut;
            f.in_opacity = cut;
        }
        TransitionKind::RgbSplit => {
            f.in_opacity = smoothstep(0.3, 0.7, p);
            f.out_rgb_split = 0.03 * env;
            f.in_rgb_split = 0.03 * env;
            f.out_scale = 1.0 + 0.06 * env;
            f.in_scale = 1.0 + 0.06 * env;
        }
        TransitionKind::Shake => {
            let off = (0.05 * env * jitter(p, 1.0), 0.035 * env * jitter(p, 3.7));
            let rot = 3.0 * env * jitter(p, 7.9);
            f.out_offset = off;
            f.in_offset = off;
            f.out_rotation = rot;
            f.in_rotation = rot;
            f.out_scale = 1.0 + 0.08 * env;
            f.in_scale = 1.0 + 0.08 * env;
            f.out_blur = 0.006 * env;
            f.in_blur = 0.006 * env;
            f.in_opacity = smoothstep(0.45, 0.55, p);
        }
        TransitionKind::LightLeak => {
            // Parábola en vez de seno: exactamente cero en los dos extremos.
            let a = 4.0 * p * (1.0 - p);
            f.in_opacity = smoothstep(0.25, 0.75, p);
            f.glows = vec![
                Glow { color: (1.0, 0.55, 0.2), alpha: 0.9 * a, cx: -0.2 + 1.4 * p, cy: 0.3, radius: 0.9 },
                Glow { color: (1.0, 0.85, 0.45), alpha: 0.8 * a, cx: 1.2 - 1.2 * p, cy: 0.75, radius: 0.7 },
            ];
        }
        TransitionKind::FilmBurn => {
            f.in_opacity = smoothstep(0.45, 0.55, p);
            f.glows = vec![
                Glow { color: (1.0, 0.45, 0.1), alpha: (2.0 * env).min(1.0), cx: 0.1, cy: 0.9, radius: 0.3 + 1.8 * env },
                Glow { color: (1.0, 0.95, 0.8), alpha: env * env, cx: 0.1, cy: 0.9, radius: 0.2 + 1.2 * env },
            ];
        }
        TransitionKind::BounceUp => f.in_offset = (0.0, 1.0 - ease_out_back(p)),
        TransitionKind::BounceLeft => f.in_offset = (1.0 - ease_out_back(p), 0.0),
        TransitionKind::Stretch => {
            f.out_stretch = (1.0 + 2.0 * io, 1.0);
            f.out_opacity = 1.0 - smoothstep(0.3, 0.6, p);
            f.in_stretch = (3.0 - 2.0 * io, 1.0);
            f.in_opacity = smoothstep(0.35, 0.7, p);
            f.out_motion_blur = (0.04 * env, 0.0);
            f.in_motion_blur = (0.04 * env, 0.0);
        }
        TransitionKind::FlipH | TransitionKind::FlipV => {
            // Media vuelta: el saliente se pliega hasta el centro y el entrante se despliega.
            let c = (PI * p).cos().abs();
            let squash = if kind == TransitionKind::FlipH { (c, 1.0) } else { (1.0, c) };
            f.out_stretch = squash;
            f.in_stretch = squash;
            f.out_scale = 1.0 - 0.15 * env;
            f.in_scale = 1.0 - 0.15 * env;
            f.out_opacity = 1.0 - cut;
            f.in_opacity = cut;
        }
        TransitionKind::ZoomSpin => {
            f.out_scale = 1.0 + 0.8 * io;
            f.out_rotation = 120.0 * io;
            f.out_blur = 0.02 * env;
            f.out_opacity = 1.0 - smoothstep(0.4, 0.6, p);
            f.in_scale = 1.8 - 0.8 * io;
            f.in_rotation = -120.0 * (1.0 - io);
            f.in_blur = 0.02 * env;
            f.in_opacity = smoothstep(0.4, 0.6, p);
        }
        TransitionKind::Bars => {
            let n = BARS as f64;
            f.in_polys = Some(
                (0..BARS)
                    .filter_map(|i| {
                        // Cada barra empieza un poco después que la anterior.
                        let t = ease_in_out((p - i as f64 * 0.06) / 0.7);
                        if t <= 0.0 {
                            return None;
                        }
                        let (x0, x1) = (i as f64 / n, (i + 1) as f64 / n);
                        let (y0, y1) = if i % 2 == 0 { (0.0, t) } else { (1.0 - t, 1.0) };
                        Some(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
                    })
                    .collect(),
            );
        }
        TransitionKind::PunchZoom => {
            f.out_scale = 1.0 + 0.25 * smoothstep(0.0, 0.5, p);
            f.in_scale = 1.25 - 0.25 * ease_out((p - 0.5) * 2.0).max(0.0) * cut;
            f.out_blur = 0.012 * env;
            f.in_blur = 0.012 * env;
            f.out_opacity = 1.0 - cut;
            f.in_opacity = cut;
        }
        TransitionKind::SoftWipeRight
        | TransitionKind::SoftWipeLeft
        | TransitionKind::SoftWipeUp
        | TransitionKind::SoftWipeDown
        | TransitionKind::SoftWipeDiagonal
        | TransitionKind::SoftIris => {
            if p < 1.0 {
                // El centro del borde va de −w/2 a 1 + w/2: al empezar no se ve nada y al
                // acabar lo cubre todo.
                let w = SOFT_WIDTH;
                let e = -w / 2.0 + io * (1.0 + w);
                let (from, to) = (e - w / 2.0, e + w / 2.0);
                f.in_soft = Some(match kind {
                    TransitionKind::SoftIris => SoftEdge::Radial { from, to },
                    _ => {
                        let angle = match kind {
                            TransitionKind::SoftWipeRight => 90.0,
                            TransitionKind::SoftWipeLeft => 270.0,
                            TransitionKind::SoftWipeUp => 0.0,
                            TransitionKind::SoftWipeDown => 180.0,
                            _ => 135.0,
                        };
                        SoftEdge::Linear { angle, from, to }
                    }
                });
            }
        }
        TransitionKind::Star | TransitionKind::Heart | TransitionKind::Hexagon | TransitionKind::Cross => {
            if p < 1.0 {
                let (outline, min_r) = shape_outline(kind);
                let aspect = aspect.max(0.01);
                // Al final, el borde más cercano pasa por las esquinas del cuadro.
                let cover = (aspect * aspect + 1.0).sqrt() / 2.0 / min_r * 1.02;
                let scale = cover * io;
                // La estrella y el hexágono giran un poco mientras crecen.
                let turn = match kind {
                    TransitionKind::Star => -72.0,
                    TransitionKind::Hexagon => 60.0,
                    TransitionKind::Cross => 45.0,
                    _ => 0.0,
                } * (1.0 - io);
                let (s, c) = turn.to_radians().sin_cos();
                let poly = outline.iter().map(|&(x, y)| (0.5 + (x * c - y * s) * scale / aspect, 0.5 + (x * s + y * c) * scale)).collect();
                f.in_polys = Some(if p > 0.0 { vec![poly] } else { vec![] });
            }
        }
    }
    f
}

/// `true` si el punto (x, y) está dentro de alguno de los polígonos (regla par-impar en cada uno).
pub fn inside_polygons(polys: &[Polygon], x: f64, y: f64) -> bool {
    polys.iter().any(|poly| {
        let mut inside = false;
        let n = poly.len();
        if n < 3 {
            return false;
        }
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            j = i;
        }
        inside
    })
}

/// Tramos `[x0, x1)` de la fila `y` que quedan dentro de los polígonos: exactamente los
/// puntos para los que `inside_polygons` es cierto, pero calculados una vez por fila (en
/// 4K, un corazón de 48 lados cuesta 48 comprobaciones por píxel si no).
pub fn polygon_row_spans(polys: &[Polygon], y: f64) -> Vec<(f64, f64)> {
    let mut spans = Vec::new();
    let mut xs = Vec::new();
    for poly in polys {
        let n = poly.len();
        if n < 3 {
            continue;
        }
        xs.clear();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if (yi > y) != (yj > y) {
                xs.push((xj - xi) * (y - yi) / (yj - yi) + xi);
            }
            j = i;
        }
        xs.sort_by(f64::total_cmp);
        // Par-impar: dentro entre el cruce 2k (incluido) y el 2k + 1 (excluido).
        spans.extend(xs.chunks_exact(2).map(|c| (c[0], c[1])));
    }
    spans
}

/// Cómo se mezcla un clip con lo que tiene debajo (como `mix-blend-mode` de CSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    /// Suma (`plus-lighter`): ideal para destellos y luces sobre fondo negro.
    Add,
    Difference,
    SoftLight,
}

impl BlendMode {
    /// Resultado de la mezcla de un canal (0–1) de fondo `b` y de la capa `s`
    /// (fórmulas de la especificación Compositing and Blending de W3C).
    pub fn blend(self, b: f32, s: f32) -> f32 {
        match self {
            BlendMode::Normal => s,
            BlendMode::Multiply => b * s,
            BlendMode::Screen => b + s - b * s,
            BlendMode::Overlay => {
                if b <= 0.5 {
                    2.0 * b * s
                } else {
                    let t = 2.0 * b - 1.0;
                    t + s - t * s
                }
            }
            BlendMode::Darken => b.min(s),
            BlendMode::Lighten => b.max(s),
            BlendMode::Add => (b + s).min(1.0),
            BlendMode::Difference => (b - s).abs(),
            BlendMode::SoftLight => {
                if s <= 0.5 {
                    b - (1.0 - 2.0 * s) * b * (1.0 - b)
                } else {
                    let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                    b + (2.0 * s - 1.0) * (d - b)
                }
            }
        }
    }
}

/// Clave de color (croma): hace transparente un color de fondo (verde, azul…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChromaKey {
    /// Color que se quita, `#rrggbb`.
    pub color: String,
    /// Cuánto se parece un píxel al color para quitarlo del todo (0–1).
    pub similarity: f64,
    /// Ancho del borde suave (0–1).
    pub softness: f64,
    /// Cuánto se quita del reflejo del color en el sujeto (0–1).
    pub spill: f64,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self { color: "#00ff00".into(), similarity: 0.4, softness: 0.1, spill: 0.5 }
    }
}

/// Valores precalculados de una clave de color (los mismos que usa el sombreador de la vista previa).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromaParams {
    /// `score = w · rgb` vale 1 en el color clave y 0 en los grises.
    pub w: [f32; 3],
    /// Dirección en la que se quita el reflejo.
    pub u: [f32; 3],
    /// Por encima de `lo` el píxel es transparente; el borde mide `soft`.
    pub lo: f32,
    pub soft: f32,
    pub spill: f32,
}

/// `#rrggbb` → (r, g, b) en 0–1.
pub fn parse_hex(c: &str) -> Option<[f64; 3]> {
    let h = c.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|x| x as f64 / 255.0);
    Some([v(0)?, v(2)?, v(4)?])
}

impl ChromaKey {
    /// Parámetros de la clave, o `None` si el color no sirve (un gris no tiene croma que quitar).
    pub fn params(&self) -> Option<ChromaParams> {
        let k = parse_hex(&self.color)?;
        let mean = (k[0] + k[1] + k[2]) / 3.0;
        let d = [k[0] - mean, k[1] - mean, k[2] - mean];
        let norm = d[0] * k[0] + d[1] * k[1] + d[2] * k[2];
        if norm < 0.01 {
            return None;
        }
        Some(ChromaParams {
            w: [(d[0] / norm) as f32, (d[1] / norm) as f32, (d[2] / norm) as f32],
            u: [d[0] as f32, d[1] as f32, d[2] as f32],
            lo: (1.0 - self.similarity.clamp(0.0, 1.0)) as f32,
            soft: self.softness.clamp(0.005, 1.0) as f32,
            spill: self.spill.clamp(0.0, 1.0) as f32,
        })
    }
}

impl ChromaParams {
    /// Aplica la clave a un píxel (0–1, sin premultiplicar): devuelve el color sin
    /// reflejo y la opacidad que deja la clave (a multiplicar por la del píxel).
    pub fn apply(&self, rgb: [f32; 3]) -> ([f32; 3], f32) {
        let score = self.w[0] * rgb[0] + self.w[1] * rgb[1] + self.w[2] * rgb[2];
        let alpha = ((self.lo - score) / self.soft).clamp(0.0, 1.0);
        let k = self.spill * score.max(0.0);
        let out = [(rgb[0] - k * self.u[0]).clamp(0.0, 1.0), (rgb[1] - k * self.u[1]).clamp(0.0, 1.0), (rgb[2] - k * self.u[2]).clamp(0.0, 1.0)];
        (out, alpha)
    }
}

/// Tipo de relleno de un clip de fondo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FillKind {
    /// Un solo color.
    #[default]
    Solid,
    /// Degradado lineal de `color` a `color2` en la dirección `angle`.
    Linear,
    /// Degradado circular desde el centro (`color`) hasta las esquinas (`color2`).
    Radial,
}

/// Fondo de color o degradado (se comporta como una imagen del tamaño del cuadro).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fill {
    pub kind: FillKind,
    pub color: String,
    pub color2: String,
    /// Ángulo del degradado lineal en grados, como en CSS: 0 = hacia arriba, 90 = hacia la derecha.
    pub angle: f64,
}

impl Default for Fill {
    fn default() -> Self {
        Self { kind: FillKind::Solid, color: "#1e2a44".into(), color2: "#0b0d12".into(), angle: 180.0 }
    }
}

impl Fill {
    pub fn validate(&self) -> std::result::Result<(), String> {
        if parse_hex(&self.color).is_none() || parse_hex(&self.color2).is_none() || !self.angle.is_finite() {
            return Err("El color del fondo no es válido.".into());
        }
        Ok(())
    }

    /// Posición (0–1) en el degradado del punto (x, y) de un cuadro de `w`×`h`
    /// (las fórmulas de `linear-gradient` y `radial-gradient(circle farthest-corner)` de CSS).
    pub fn t_at(&self, x: f64, y: f64, w: f64, h: f64) -> f64 {
        let (cx, cy) = (x - w / 2.0, y - h / 2.0);
        match self.kind {
            FillKind::Solid => 0.0,
            FillKind::Linear => {
                let (s, c) = self.angle.to_radians().sin_cos();
                // Longitud de la línea del degradado: llega justo a las esquinas.
                let len = (w * s).abs() + (h * c).abs();
                ((cx * s - cy * c) / len.max(1e-9) + 0.5).clamp(0.0, 1.0)
            }
            FillKind::Radial => {
                let r = (w * w + h * h).sqrt() / 2.0;
                ((cx * cx + cy * cy).sqrt() / r.max(1e-9)).clamp(0.0, 1.0)
            }
        }
    }
}

/// Ecualización predefinida del sonido de un clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EqPreset {
    #[default]
    None,
    /// Voz más clara: quita retumbe y graves sobrantes y realza la presencia.
    Voice,
    /// Más graves.
    BassBoost,
    /// Quita graves (viento, golpes, zumbidos).
    BassCut,
    /// Más agudos (más brillo).
    Treble,
    /// Efecto radio o teléfono.
    Radio,
}

/// Efectos de voz (después de la ecualización): eco y reverberación de sala.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum VoiceFx {
    #[default]
    None,
    /// Tres repeticiones que se apagan (como en un valle).
    Echo,
    /// Habitación: reverberación corta.
    Room,
    /// Sala grande: reverberación larga.
    Hall,
}

/// Ruido pseudoaleatorio en −1…1 a partir de un entero (el mismo en `audioFx.ts`, con
/// aritmética de 32 bits para que dé exactamente lo mismo en los dos lados).
pub fn noise_u32(k: u32) -> f64 {
    let mut x = k.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x as f64 / 4_294_967_295.0 * 2.0 - 1.0
}

impl VoiceFx {
    /// Repeticiones del eco: (retardo en segundos, ganancia).
    pub fn echo_taps(self) -> &'static [(f64, f64)] {
        match self {
            VoiceFx::Echo => &[(0.28, 0.45), (0.56, 0.2), (0.84, 0.09)],
            _ => &[],
        }
    }

    /// Respuesta al impulso de la reverberación (sin el sonido directo, que se suma
    /// aparte) a `sample_rate`: ruido que se apaga exponencialmente tras un pequeño
    /// retardo, con la energía fijada (no depende de la frecuencia de muestreo).
    pub fn reverb_ir(self, sample_rate: f64) -> Vec<f32> {
        let (pre, tau, len, wet) = match self {
            VoiceFx::Room => (0.012, 0.12, 0.7, 0.3),
            VoiceFx::Hall => (0.03, 0.55, 2.6, 0.4),
            _ => return Vec::new(),
        };
        let n = (len * sample_rate).round() as usize;
        let raw: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / sample_rate;
                if t < pre {
                    0.0
                } else {
                    noise_u32((t * 48_000.0).floor() as u32) * (-(t - pre) / tau).exp()
                }
            })
            .collect();
        let energy: f64 = raw.iter().map(|v| v * v).sum();
        let k = if energy > 0.0 { wet / energy.sqrt() } else { 0.0 };
        raw.iter().map(|v| (v * k) as f32).collect()
    }
}

/// Tipo de filtro biquad («Audio EQ Cookbook»), el mismo en Web Audio y en FFmpeg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BiquadKind {
    Highpass,
    Lowpass,
    Peaking,
    Lowshelf,
    Highshelf,
}

/// Un filtro de la ecualización: frecuencia (Hz), Q y ganancia (dB, en picos y estantes).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Biquad {
    pub kind: BiquadKind,
    pub freq: f64,
    pub q: f64,
    pub gain: f64,
}

impl Biquad {
    /// Coeficientes normalizados `[b0, b1, b2, a1, a2]` («Audio EQ Cookbook», las mismas
    /// fórmulas que los filtros de FFmpeg de `EqPreset::ffmpeg_chain`).
    pub fn coefficients(&self, sample_rate: f64) -> [f64; 5] {
        let w0 = 2.0 * std::f64::consts::PI * (self.freq / sample_rate).clamp(1e-6, 0.4999);
        let (sin, cos) = w0.sin_cos();
        let a = 10f64.powf(self.gain / 40.0);
        let (b, d) = match self.kind {
            BiquadKind::Lowpass | BiquadKind::Highpass | BiquadKind::Peaking => {
                let alpha = sin / (2.0 * self.q.max(1e-6));
                match self.kind {
                    BiquadKind::Lowpass => ([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]),
                    BiquadKind::Highpass => ([(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]),
                    _ => ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]),
                }
            }
            BiquadKind::Lowshelf | BiquadKind::Highshelf => {
                // Pendiente S = 1, como en Web Audio y en la cadena de FFmpeg.
                let alpha = sin / 2.0 * std::f64::consts::SQRT_2;
                let k = 2.0 * a.sqrt() * alpha;
                if self.kind == BiquadKind::Lowshelf {
                    (
                        [a * ((a + 1.0) - (a - 1.0) * cos + k), 2.0 * a * ((a - 1.0) - (a + 1.0) * cos), a * ((a + 1.0) - (a - 1.0) * cos - k)],
                        [(a + 1.0) + (a - 1.0) * cos + k, -2.0 * ((a - 1.0) + (a + 1.0) * cos), (a + 1.0) + (a - 1.0) * cos - k],
                    )
                } else {
                    (
                        [a * ((a + 1.0) + (a - 1.0) * cos + k), -2.0 * a * ((a - 1.0) + (a + 1.0) * cos), a * ((a + 1.0) + (a - 1.0) * cos - k)],
                        [(a + 1.0) - (a - 1.0) * cos + k, 2.0 * ((a - 1.0) - (a + 1.0) * cos), (a + 1.0) - (a - 1.0) * cos - k],
                    )
                }
            }
        };
        [b[0] / d[0], b[1] / d[0], b[2] / d[0], d[1] / d[0], d[2] / d[0]]
    }
}

const fn bq(kind: BiquadKind, freq: f64, q: f64, gain: f64) -> Biquad {
    Biquad { kind, freq, q, gain }
}

impl EqPreset {
    /// Filtros del preajuste, en orden (los mismos que `EQ_PRESETS` en src/lib/audioFx.ts).
    pub fn filters(self) -> &'static [Biquad] {
        use BiquadKind::*;
        const Q: f64 = std::f64::consts::FRAC_1_SQRT_2;
        const VOICE: [Biquad; 3] = [bq(Highpass, 90.0, Q, 0.0), bq(Peaking, 250.0, 1.0, -2.0), bq(Peaking, 3000.0, 1.0, 4.0)];
        const BASS_BOOST: [Biquad; 1] = [bq(Lowshelf, 120.0, Q, 6.0)];
        const BASS_CUT: [Biquad; 1] = [bq(Highpass, 120.0, Q, 0.0)];
        const TREBLE: [Biquad; 1] = [bq(Highshelf, 6000.0, Q, 5.0)];
        const RADIO: [Biquad; 3] = [bq(Highpass, 400.0, Q, 0.0), bq(Lowpass, 3000.0, Q, 0.0), bq(Peaking, 1500.0, 1.0, 4.0)];
        match self {
            EqPreset::None => &[],
            EqPreset::Voice => &VOICE,
            EqPreset::BassBoost => &BASS_BOOST,
            EqPreset::BassCut => &BASS_CUT,
            EqPreset::Treble => &TREBLE,
            EqPreset::Radio => &RADIO,
        }
    }

    /// Cadena de filtros de FFmpeg equivalente (o `None` sin ecualización).
    pub fn ffmpeg_chain(self) -> Option<String> {
        let parts: Vec<String> = self
            .filters()
            .iter()
            .map(|f| match f.kind {
                BiquadKind::Highpass => format!("highpass=f={}:poles=2:width_type=q:width={:.6}", f.freq, f.q),
                BiquadKind::Lowpass => format!("lowpass=f={}:poles=2:width_type=q:width={:.6}", f.freq, f.q),
                BiquadKind::Peaking => format!("equalizer=f={}:width_type=q:width={:.6}:gain={}", f.freq, f.q, f.gain),
                // Los estantes de Web Audio tienen pendiente S = 1.
                BiquadKind::Lowshelf => format!("lowshelf=f={}:width_type=s:width=1:gain={}", f.freq, f.gain),
                BiquadKind::Highshelf => format!("highshelf=f={}:width_type=s:width=1:gain={}", f.freq, f.gain),
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(","))
    }
}

/// Cómo se llega desde un fotograma clave al siguiente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Ease {
    /// Velocidad constante.
    Linear,
    /// Arranca y frena suavemente.
    #[default]
    Smooth,
    /// Mantiene el valor hasta el siguiente fotograma clave (salto).
    Hold,
}

/// Valor de una propiedad en un fotograma del clip (relativo a su inicio).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub frame: i64,
    pub value: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub ease: Ease,
}

/// Valor de una lista de fotogramas clave (ordenada) en el fotograma `f`.
/// Antes del primero vale lo que el primero; después del último, lo que el último.
pub fn eval_keys(keys: &[Key], f: f64) -> Option<f64> {
    let first = keys.first()?;
    let last = keys.last()?;
    if f <= first.frame as f64 {
        return Some(first.value);
    }
    if f >= last.frame as f64 {
        return Some(last.value);
    }
    let i = keys.partition_point(|k| (k.frame as f64) <= f).saturating_sub(1);
    let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
    let span = (b.frame - a.frame) as f64;
    if span <= 0.0 {
        return Some(b.value);
    }
    let t = (f - a.frame as f64) / span;
    let t = match a.ease {
        Ease::Linear => t,
        Ease::Smooth => ease_in_out(t),
        Ease::Hold => 0.0,
    };
    Some(a.value + (b.value - a.value) * t)
}

/// Propiedades animables con fotogramas clave.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Keyframes {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub x: Vec<Key>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub y: Vec<Key>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scale: Vec<Key>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rotation: Vec<Key>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub opacity: Vec<Key>,
    /// Ganancia lineal del sonido (como `Clip::volume`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub volume: Vec<Key>,
}

/// Máximo de fotogramas clave por propiedad.
pub const MAX_KEYS: usize = 500;

impl Keyframes {
    pub fn is_empty(&self) -> bool {
        self.lists().iter().all(|l| l.is_empty())
    }

    fn lists(&self) -> [&Vec<Key>; 6] {
        [&self.x, &self.y, &self.scale, &self.rotation, &self.opacity, &self.volume]
    }

    fn lists_mut(&mut self) -> [&mut Vec<Key>; 6] {
        [&mut self.x, &mut self.y, &mut self.scale, &mut self.rotation, &mut self.opacity, &mut self.volume]
    }

    /// Desplaza todos los fotogramas clave (cuando cambia el inicio del clip pero
    /// el contenido se queda donde estaba, p. ej. al recortar por delante).
    pub fn shift(&mut self, delta: i64) {
        if delta == 0 {
            return;
        }
        for l in self.lists_mut() {
            for k in l.iter_mut() {
                k.frame += delta;
            }
        }
    }

    /// Escala la posición de los fotogramas clave (cambio de velocidad).
    pub fn rescale(&mut self, factor: f64) {
        if (factor - 1.0).abs() < 1e-12 || !factor.is_finite() || factor <= 0.0 {
            return;
        }
        for l in self.lists_mut() {
            for k in l.iter_mut() {
                k.frame = (k.frame as f64 * factor).round() as i64;
            }
            // Dos claves que caen en el mismo fotograma: se queda la última.
            l.dedup_by(|b, a| {
                if a.frame == b.frame {
                    *a = *b;
                    true
                } else {
                    false
                }
            });
        }
    }

    /// Ordena por fotograma y elimina duplicados (gana la última escrita).
    pub fn normalize(&mut self) {
        for l in self.lists_mut() {
            l.sort_by_key(|k| k.frame);
            let mut out: Vec<Key> = Vec::with_capacity(l.len());
            for k in l.drain(..) {
                match out.last_mut() {
                    Some(last) if last.frame == k.frame => *last = k,
                    _ => out.push(k),
                }
            }
            *l = out;
        }
    }

    fn validate(&self) -> std::result::Result<(), String> {
        let ok = |l: &Vec<Key>, lo: f64, hi: f64| l.len() <= MAX_KEYS && l.iter().all(|k| k.value.is_finite() && (lo..=hi).contains(&k.value));
        if !(ok(&self.x, -10.0, 10.0)
            && ok(&self.y, -10.0, 10.0)
            && ok(&self.scale, 0.01, 20.0)
            && ok(&self.rotation, -36000.0, 36000.0)
            && ok(&self.opacity, 0.0, 1.0)
            && ok(&self.volume, 0.0, 4.0))
        {
            return Err("Un fotograma clave está fuera de rango.".into());
        }
        Ok(())
    }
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
    /// Aparición progresiva del texto al empezar el clip.
    #[serde(skip_serializing_if = "Reveal::is_none")]
    pub reveal: Reveal,
}

/// Cómo aparece un texto: letra a letra, palabra a palabra o línea a línea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RevealKind {
    #[default]
    None,
    Typewriter,
    Words,
    Lines,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Reveal {
    pub kind: RevealKind,
    /// Duración de la aparición en fotogramas.
    pub frames: i64,
}

impl Reveal {
    pub fn is_none(&self) -> bool {
        self.kind == RevealKind::None || self.frames <= 0
    }

    /// Progreso (0–1) en el fotograma `local` del clip, o `None` si ya se ve entero.
    pub fn progress(&self, local: f64) -> Option<f64> {
        if self.is_none() {
            return None;
        }
        let p = ((local + 0.5) / self.frames as f64).clamp(0.0, 1.0);
        (p < 1.0).then_some(p)
    }
}

/// Zona de la imagen de un texto que ocupa un carácter (fracciones del ancho y del alto).
/// Las zonas se tocan entre sí y cubren toda la imagen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevealUnit {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub word: u32,
    pub line: u32,
}

/// Rectángulos visibles de un texto que aparece (`kind`) con progreso `p` (0–1).
/// Se ven las primeras ⌈p·n⌉ letras, palabras o líneas.
pub fn reveal_rects(units: &[RevealUnit], kind: RevealKind, p: f64) -> Vec<[f64; 4]> {
    let key = |u: &RevealUnit, i: usize| match kind {
        RevealKind::Words => u.word as usize,
        RevealKind::Lines => u.line as usize,
        _ => i,
    };
    let groups = units.iter().enumerate().map(|(i, u)| key(u, i) + 1).max().unwrap_or(0);
    let shown = (p.clamp(0.0, 1.0) * groups as f64).ceil() as usize;
    units.iter().enumerate().filter(|(i, u)| key(u, *i) < shown).map(|(_, u)| [u.x0, u.y0, u.x1, u.y1]).collect()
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
            reveal: Reveal::default(),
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
    #[serde(skip_serializing_if = "Crop::is_none")]
    pub crop: Crop,
    #[serde(skip_serializing_if = "Keyframes::is_empty")]
    pub keyframes: Keyframes,
    #[serde(skip_serializing_if = "is_default")]
    pub blend: BlendMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chroma: Option<ChromaKey>,
    /// LUT 3D del proyecto que se aplica al clip (tras la clave y antes del color).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lut: Option<LutRef>,
    /// Efecto continuo (temblor, pulso, fallo digital…) durante todo el clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<ClipEffect>,
}

/// Efectos de vídeo que duran todo el clip, como los de los editores de móvil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    /// Cámara en mano nerviosa.
    Shake,
    /// Ráfagas de fallo digital: saltos, estirones y separación de colores.
    Glitch,
    /// Separación de colores que va y viene.
    RgbPulse,
    /// Golpes de zoom a ritmo (dos por segundo a velocidad normal).
    ZoomPulse,
    /// Latido doble.
    Heartbeat,
    /// Desenfoque que va y viene.
    BlurPulse,
    /// Parpadeo como de luz que falla.
    Flicker,
    /// Flota suavemente.
    Float,
    /// Se balancea a un lado y a otro.
    Swing,
}

impl EffectKind {
    pub const ALL: [EffectKind; 9] = [
        Self::Shake,
        Self::Glitch,
        Self::RgbPulse,
        Self::ZoomPulse,
        Self::Heartbeat,
        Self::BlurPulse,
        Self::Flicker,
        Self::Float,
        Self::Swing,
    ];

    /// `true` si desenfoca o separa colores (la imagen tiene que procesarse entera).
    pub fn processes_image(self) -> bool {
        matches!(self, Self::Glitch | Self::RgbPulse | Self::BlurPulse)
    }
}

/// Efecto aplicado a un clip: intensidad (0–1) y rapidez (1 = normal).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipEffect {
    pub kind: EffectKind,
    #[serde(default = "full_intensity")]
    pub intensity: f64,
    #[serde(default = "full_intensity")]
    pub speed: f64,
}

impl ClipEffect {
    /// Suma el efecto al estado animado en el segundo `t` desde el inicio del clip.
    pub fn apply(&self, st: &mut AnimatedState, t: f64) {
        use std::f64::consts::TAU;
        let i = self.intensity.clamp(0.0, 1.0);
        let t = t * self.speed.clamp(0.1, 8.0);
        match self.kind {
            EffectKind::Shake => {
                // Cambia unas doce veces por segundo, como una cámara en mano.
                let k = (t * 12.0).floor();
                st.dx += 0.02 * i * jitter(k, 1.0);
                st.dy += 0.02 * i * jitter(k, 2.0);
                st.rotation += 1.5 * i * jitter(k, 3.0);
                st.scale *= 1.0 + 0.04 * i;
            }
            EffectKind::Glitch => {
                // Una ráfaga corta cada dos tercios de segundo.
                if (t * 1.5).fract() < 0.18 {
                    let k = jitter((t * 24.0).floor(), 4.0);
                    st.dx += 0.03 * i * k;
                    st.rgb_split += 0.006 * i + 0.02 * i * k.abs();
                    st.stretch.0 *= 1.0 + 0.04 * i * k;
                }
            }
            EffectKind::RgbPulse => st.rgb_split += 0.012 * i * (0.5 + 0.5 * (TAU * 1.2 * t).sin()),
            EffectKind::ZoomPulse => st.scale *= 1.0 + 0.08 * i * (-8.0 * (t * 2.0).fract()).exp(),
            EffectKind::Heartbeat => {
                let p = (t * 1.2).fract();
                let bump = |c: f64| (-((p - c) / 0.05).powi(2)).exp();
                st.scale *= 1.0 + 0.06 * i * (bump(0.1) + 0.6 * bump(0.3));
            }
            EffectKind::BlurPulse => st.blur = st.blur.hypot(0.01 * i * (0.5 - 0.5 * (TAU * 0.8 * t).cos())),
            EffectKind::Flicker => st.opacity *= 1.0 - 0.5 * i * jitter((t * 15.0).floor(), 5.0).max(0.0),
            EffectKind::Float => {
                st.dy += 0.015 * i * (TAU * 0.4 * t).sin();
                st.rotation += i * (TAU * 0.27 * t).sin();
            }
            EffectKind::Swing => st.rotation += 4.0 * i * (TAU * 0.5 * t).sin(),
        }
    }
}

/// Una LUT de la lista del proyecto aplicada a un clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LutRef {
    pub id: uuid::Uuid,
    /// Mezcla con el original (0–1).
    #[serde(default = "full_intensity")]
    pub intensity: f64,
}

fn full_intensity() -> f64 {
    1.0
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
            crop: Crop::default(),
            keyframes: Keyframes::default(),
            blend: BlendMode::Normal,
            chroma: None,
            lut: None,
            effect: None,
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
        if self.lut.as_ref().is_some_and(|l| !(0.0..=1.0).contains(&l.intensity)) {
            return Err("La intensidad de la LUT debe estar entre 0 y 100 %.".into());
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
        let w = &c.wheels;
        if !(w.lift.iter().all(|&v| ok(v, -1.0, 1.0)) && w.gamma.iter().all(|&v| ok(v, 0.2, 5.0)) && w.gain.iter().all(|&v| ok(v, 0.0, 4.0))) {
            return Err("Una rueda de color está fuera de rango.".into());
        }
        if let Some(e) = &self.effect {
            if !(ok(e.intensity, 0.0, 1.0) && ok(e.speed, 0.1, 8.0)) {
                return Err("La intensidad del efecto debe estar entre 0 y 100 % y su rapidez entre 0,1× y 8×.".into());
            }
        }
        let cr = &self.crop;
        if !(ok(cr.left, 0.0, 0.95) && ok(cr.right, 0.0, 0.95) && ok(cr.top, 0.0, 0.95) && ok(cr.bottom, 0.0, 0.95)) || cr.left + cr.right > 0.95 || cr.top + cr.bottom > 0.95 {
            return Err("El recorte deja el clip sin imagen.".into());
        }
        if let Some(k) = &self.chroma {
            if !(ok(k.similarity, 0.0, 1.0) && ok(k.softness, 0.0, 1.0) && ok(k.spill, 0.0, 1.0)) || parse_hex(&k.color).is_none() {
                return Err("La clave de color no es válida.".into());
            }
        }
        self.keyframes.validate()
    }

    /// Transformación en el fotograma `local` del clip, con sus fotogramas clave.
    pub fn transform_at(&self, local: f64) -> Transform {
        let k = &self.keyframes;
        let mut t = self.transform;
        if let Some(v) = eval_keys(&k.x, local) {
            t.x = v;
        }
        if let Some(v) = eval_keys(&k.y, local) {
            t.y = v;
        }
        if let Some(v) = eval_keys(&k.scale, local) {
            t.scale = v;
        }
        if let Some(v) = eval_keys(&k.rotation, local) {
            t.rotation = v;
        }
        t
    }

    /// Opacidad en el fotograma `local` (sin fundidos ni animaciones).
    pub fn opacity_at(&self, local: f64) -> f64 {
        eval_keys(&self.keyframes.opacity, local).unwrap_or(self.opacity)
    }

    /// Mayor escala que alcanza el clip (para decodificarlo con nitidez).
    pub fn max_scale(&self) -> f64 {
        self.keyframes.scale.iter().map(|k| k.value).fold(self.transform.scale, f64::max)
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
        let start = transition_frame(TransitionKind::Dissolve, 0.0, 16.0 / 9.0);
        let end = transition_frame(TransitionKind::Dissolve, 1.0, 16.0 / 9.0);
        assert_eq!((start.in_opacity, end.in_opacity), (0.0, 1.0));
        let mid = transition_frame(TransitionKind::DipToBlack, 0.5, 16.0 / 9.0);
        assert_eq!(mid.out_opacity, 0.0);
        assert_eq!(mid.dip, Some((0.0, 1.0)));
        let w = transition_frame(TransitionKind::WipeRight, 0.25, 16.0 / 9.0);
        assert_eq!(w.in_rect, (0.0, 0.0, 0.25, 1.0));
    }

    /// ¿Se ve el clip entrante en el punto (x, y) del cuadro? (sin contar desplazamientos)
    fn in_visible(f: &TransitionFrame, x: f64, y: f64) -> bool {
        let (x0, y0, x1, y1) = f.in_rect;
        let in_rect = x >= x0 && x < x1 && y >= y0 && y < y1;
        let in_iris = f.in_iris.is_none_or(|r| {
            let (dx, dy) = ((x - 0.5) * 16.0 / 9.0, y - 0.5);
            (dx * dx + dy * dy).sqrt() <= r * ((16.0f64 / 9.0).powi(2) + 1.0).sqrt() / 2.0
        });
        let in_polys = f.in_polys.as_ref().is_none_or(|p| inside_polygons(p, x, y));
        let in_soft = f.in_soft.is_none_or(|s| s.alpha(x * 16.0 / 9.0, y, 16.0 / 9.0, 1.0) > 0.0);
        f.in_opacity > 0.0 && in_rect && in_iris && in_polys && in_soft
    }

    #[test]
    fn every_transition_starts_on_the_outgoing_and_ends_on_the_incoming() {
        let grid: Vec<(f64, f64)> = (0..10).flat_map(|i| (0..10).map(move |j| ((i as f64 + 0.5) / 10.0, (j as f64 + 0.5) / 10.0))).collect();
        for kind in TransitionKind::ALL {
            let a = transition_frame(kind, 0.0, 16.0 / 9.0);
            assert_eq!((a.out_opacity, a.out_offset, a.out_scale, a.out_rotation, a.out_blur), (1.0, (0.0, 0.0), 1.0, 0.0, 0.0), "{kind:?}: el saliente intacto al empezar");
            assert!(a.dip.is_none_or(|d| d.1 == 0.0) && a.flash.is_none_or(|d| d.1 == 0.0), "{kind:?}");
            assert_eq!((a.out_stretch, a.out_motion_blur, a.out_rgb_split), ((1.0, 1.0), (0.0, 0.0), 0.0), "{kind:?}: sin efectos al empezar");
            assert!(a.glows.iter().all(|g| g.alpha == 0.0), "{kind:?}: sin luces al empezar");
            let hidden = a.in_offset.0.abs() >= 1.0 || a.in_offset.1.abs() >= 1.0 || a.in_scale <= 0.05 && a.in_opacity <= 0.0 || grid.iter().all(|&(x, y)| !in_visible(&a, x, y));
            assert!(hidden, "{kind:?}: el entrante no se ve al empezar");
            let b = transition_frame(kind, 1.0, 16.0 / 9.0);
            assert_eq!((b.in_opacity, b.in_offset, b.in_scale, b.in_rotation, b.in_blur), (1.0, (0.0, 0.0), 1.0, 0.0, 0.0), "{kind:?}: el entrante en su sitio al terminar");
            assert!(grid.iter().all(|&(x, y)| in_visible(&b, x, y)), "{kind:?}: el entrante cubre todo al terminar");
            assert!(b.flash.is_none_or(|d| d.1 == 0.0), "{kind:?}");
            assert_eq!((b.in_stretch, b.in_motion_blur, b.in_rgb_split), ((1.0, 1.0), (0.0, 0.0), 0.0), "{kind:?}: sin efectos al terminar");
            assert!(b.glows.iter().all(|g| g.alpha == 0.0), "{kind:?}: sin luces al terminar");
        }
    }

    #[test]
    fn new_transitions_match_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let c = transition_frame(TransitionKind::CrossZoom, 0.5, 16.0 / 9.0);
        assert!((c.out_scale - 1.5).abs() < 1e-9 && (c.in_scale - 1.5).abs() < 1e-9 && (c.in_opacity - 0.5).abs() < 1e-9);
        let b = transition_frame(TransitionKind::BlindsV, 0.5, 16.0 / 9.0);
        let polys = b.in_polys.unwrap();
        assert_eq!(polys.len(), BLINDS);
        assert_eq!(polys[1], vec![(0.125, 0.0), (0.1875, 0.0), (0.1875, 1.0), (0.125, 1.0)]);
        let k = transition_frame(TransitionKind::ClockWipe, 0.25, 16.0 / 9.0);
        let poly = &k.in_polys.unwrap()[0];
        assert!(inside_polygons(std::slice::from_ref(poly), 0.75, 0.25), "primer cuadrante");
        assert!(!inside_polygons(std::slice::from_ref(poly), 0.25, 0.25), "cuarto cuadrante aún no");
        let fl = transition_frame(TransitionKind::Flash, 0.5, 1.0);
        assert_eq!(fl.flash, Some((1.0, 1.0)));
        let w = transition_frame(TransitionKind::WhipLeft, 0.5, 1.0);
        assert!((w.out_offset.0 + 0.5).abs() < 1e-9 && (w.in_blur - 0.04).abs() < 1e-9);
    }

    #[test]
    fn clip_animations_end_in_place_and_match_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let kinds = [
            AnimKind::Rotate,
            AnimKind::Bounce,
            AnimKind::BlurIn,
            AnimKind::Swing,
            AnimKind::Drop,
            AnimKind::SwipeIn,
            AnimKind::StretchIn,
            AnimKind::Flip,
            AnimKind::Spiral,
            AnimKind::Shake,
            AnimKind::Glitch,
        ];
        let none = Animation { kind: AnimKind::None, frames: 0 };
        for kind in kinds {
            let a = Animation { kind, frames: 30 };
            // Pasada la animación de entrada, el clip está tal cual.
            let s = animate(40.0, 100.0, 0, 0, a, none);
            assert_eq!((s.opacity, s.dx, s.dy, s.scale, s.rotation, s.blur), (1.0, 0.0, 0.0, 1.0, 0.0, 0.0), "{kind:?}");
            assert_eq!((s.motion_blur, s.stretch, s.rgb_split), ((0.0, 0.0), (1.0, 1.0), 0.0), "{kind:?}");
            // Al empezar la entrada (y al acabar la salida) el clip no se ve o está fuera.
            let first = animate(-0.5, 100.0, 0, 0, a, none);
            let hidden = |s: &AnimatedState| s.opacity <= 0.0 || s.dx.abs() >= 1.0 || s.dy.abs() >= 1.0 || s.stretch.0 <= 0.0;
            assert!(hidden(&first), "{kind:?}: se ve al empezar {first:?}");
            let last = animate(99.5, 100.0, 0, 0, none, a);
            assert!(hidden(&last), "{kind:?}: se ve al acabar {last:?}");
        }
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let at = |kind| animate(9.0, 100.0, 0, 0, Animation { kind, frames: 30 }, none);
        let r = at(AnimKind::Rotate);
        assert!(near(r.rotation, -57.43416666666667) && near(r.scale, 0.8404606481481481));
        assert!(near(at(AnimKind::Bounce).scale, 0.9527686783981482));
        assert!(near(at(AnimKind::Swing).rotation, -9.223911669669036));
        assert!(near(at(AnimKind::Drop).dy, -0.24164930555555564));
        let g = at(AnimKind::Glitch);
        assert!(near(g.dx, -0.012064361505770251) && near(g.rgb_split, 0.0205));
    }

    #[test]
    fn eq_biquads_have_the_expected_response() {
        // |H(e^{jw})| de unos coeficientes [b0, b1, b2, a1, a2].
        let mag = |k: [f64; 5], f: f64, sr: f64| {
            let w = 2.0 * std::f64::consts::PI * f / sr;
            let z1 = (w.cos(), -w.sin());
            let z2 = ((2.0 * w).cos(), -(2.0 * w).sin());
            let num = (k[0] + k[1] * z1.0 + k[2] * z2.0, k[1] * z1.1 + k[2] * z2.1);
            let den = (1.0 + k[3] * z1.0 + k[4] * z2.0, k[3] * z1.1 + k[4] * z2.1);
            num.0.hypot(num.1) / den.0.hypot(den.1)
        };
        let db = |m: f64| 20.0 * m.log10();
        let sr = 48_000.0;
        let peak = Biquad { kind: BiquadKind::Peaking, freq: 3000.0, q: 1.0, gain: 4.0 }.coefficients(sr);
        assert!((db(mag(peak, 3000.0, sr)) - 4.0).abs() < 1e-9 && db(mag(peak, 50.0, sr)).abs() < 0.05);
        let low = Biquad { kind: BiquadKind::Lowshelf, freq: 120.0, q: 0.7, gain: 6.0 }.coefficients(sr);
        assert!((db(mag(low, 1.0, sr)) - 6.0).abs() < 0.01 && db(mag(low, 10_000.0, sr)).abs() < 0.05);
        assert!((db(mag(low, 120.0, sr)) - 3.0).abs() < 0.05, "a mitad de ganancia en la frecuencia del estante");
        let high = Biquad { kind: BiquadKind::Highshelf, freq: 6000.0, q: 0.7, gain: 5.0 }.coefficients(sr);
        assert!((db(mag(high, 23_900.0, sr)) - 5.0).abs() < 0.05 && db(mag(high, 100.0, sr)).abs() < 0.05);
        let hp = Biquad { kind: BiquadKind::Highpass, freq: 400.0, q: std::f64::consts::FRAC_1_SQRT_2, gain: 0.0 }.coefficients(sr);
        assert!((db(mag(hp, 400.0, sr)) + 3.0103).abs() < 0.01 && mag(hp, 10.0, sr) < 0.001);
        let lp = Biquad { kind: BiquadKind::Lowpass, freq: 3000.0, q: std::f64::consts::FRAC_1_SQRT_2, gain: 0.0 }.coefficients(sr);
        assert!((db(mag(lp, 3000.0, sr)) + 3.0103).abs() < 0.01 && db(mag(lp, 20.0, sr)).abs() < 0.001);
    }

    #[test]
    fn clip_effects_match_shared_reference_values() {
        // Los mismos valores se comprueban en src/lib/look.test.ts.
        let neutral = AnimatedState { opacity: 1.0, dx: 0.0, dy: 0.0, scale: 1.0, rotation: 0.0, blur: 0.0, motion_blur: (0.0, 0.0), stretch: (1.0, 1.0), rgb_split: 0.0 };
        let at = |kind, t: f64| {
            let mut st = neutral;
            ClipEffect { kind, intensity: 0.8, speed: 1.0 }.apply(&mut st, t);
            st
        };
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let s = at(EffectKind::Shake, 0.37);
        assert!(close(s.dx, 0.005870721907204586) && close(s.dy, -0.004282502540314004) && close(s.rotation, 1.0171010204956459) && close(s.scale, 1.032));
        let g = at(EffectKind::Glitch, 0.05);
        assert!(close(g.dx, -0.00846206063877689) && close(g.stretch.0, 0.9887172524816308) && close(g.rgb_split, 0.010441373759184594));
        assert_eq!(at(EffectKind::Glitch, 0.3), neutral, "entre ráfagas, nada");
        assert!(close(at(EffectKind::ZoomPulse, 0.6).scale, 1.0129213771516579));
        assert!(close(at(EffectKind::Heartbeat, 0.1).scale, 1.040902969624544));
        assert!(close(at(EffectKind::Flicker, 0.3).opacity, 0.8863104404264819));
        let f = at(EffectKind::Float, 1.3);
        assert!(close(f.dy, -0.0015039988027716516) && close(f.rotation, 0.6442463085688974));
        // Sin intensidad no hace nada.
        let mut st = neutral;
        ClipEffect { kind: EffectKind::Shake, intensity: 0.0, speed: 1.0 }.apply(&mut st, 0.37);
        assert_eq!(st, neutral);
    }

    #[test]
    fn voice_effects_match_shared_reference_values() {
        // Los mismos valores se comprueban en src/lib/audioFx.test.ts.
        assert!((noise_u32(0) + 0.7578458254593066).abs() < 1e-15 && (noise_u32(12345) - 0.8089294973315972).abs() < 1e-15);
        let room = VoiceFx::Room.reverb_ir(8000.0);
        assert_eq!(room.len(), 5600);
        assert!((room[200] - 0.000069433714).abs() < 1e-9 && (VoiceFx::Hall.reverb_ir(8000.0)[5000] + 0.0047021424).abs() < 1e-9);
        // La energía no depende de la frecuencia de muestreo.
        let energy = |ir: Vec<f32>| ir.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        assert!((energy(VoiceFx::Hall.reverb_ir(44_100.0)) - 0.16).abs() < 1e-6 && (energy(VoiceFx::Hall.reverb_ir(48_000.0)) - 0.16).abs() < 1e-6);
        assert!(VoiceFx::Echo.reverb_ir(48_000.0).is_empty() && VoiceFx::None.echo_taps().is_empty());
    }

    #[test]
    fn color_wheels_match_shared_reference_values() {
        // Los mismos valores se comprueban en src/lib/look.test.ts.
        let w = ColorWheels { lift: [0.1, 0.0, -0.05], gamma: [1.2, 1.0, 0.8], gain: [1.1, 0.9, 1.0] };
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let (s, i, e) = w.transfer(0);
        assert!(close(s, 0.9900000000000001) && close(i, 0.11000000000000001) && close(e, 0.8333333333333334));
        assert!(close(w.apply(0, 0.3), 0.47278316937950327));
        assert!(close(w.apply(1, 0.7), 0.63));
        assert!(close(w.apply(2, 0.02), 0.0));
        assert!(close(w.apply(2, 0.5), 0.3943365313847017));
        // Neutras: no cambian nada y no se guardan en el proyecto.
        let n = ColorWheels::default();
        assert!((0..=10).all(|v| close(n.apply(1, v as f64 / 10.0), v as f64 / 10.0)));
        let json = serde_json::to_value(ColorAdjust::default()).unwrap();
        assert!(json.get("wheels").is_none());
    }

    #[test]
    fn soft_edges_match_shared_reference_values() {
        // Los mismos valores se comprueban en src/lib/look.test.ts.
        let lin = SoftEdge::Linear { angle: 90.0, from: 0.3, to: 0.6 };
        assert!((lin.alpha(0.45 * 16.0, 4.0, 16.0, 9.0) - 0.5).abs() < 1e-12);
        assert_eq!(lin.alpha(1.0, 4.0, 16.0, 9.0), 1.0);
        assert_eq!(lin.alpha(15.0, 4.0, 16.0, 9.0), 0.0);
        let diag = SoftEdge::Linear { angle: 135.0, from: 0.2, to: 0.7 };
        assert!((diag.alpha(5.0, 3.0, 16.0, 9.0) - 0.76).abs() < 1e-12);
        assert!((SoftEdge::Radial { from: 0.1, to: 0.5 }.alpha(11.0, 2.0, 16.0, 9.0) - 0.18637147556950326).abs() < 1e-12);
        let mid = transition_frame(TransitionKind::SoftWipeRight, 0.5, 16.0 / 9.0).in_soft.unwrap();
        assert_eq!(mid, SoftEdge::Linear { angle: 90.0, from: 0.5 - SOFT_WIDTH / 2.0, to: 0.5 + SOFT_WIDTH / 2.0 });
    }

    #[test]
    fn row_spans_give_the_same_answer_as_the_point_test() {
        // Formas de todas las transiciones con polígonos, en muchos puntos de cada fila.
        for kind in TransitionKind::ALL {
            for p in [0.2, 0.5, 0.8] {
                let Some(polys) = transition_frame(kind, p, 16.0 / 9.0).in_polys else { continue };
                for j in 0..60 {
                    let y = (j as f64 + 0.5) / 60.0;
                    let spans = polygon_row_spans(&polys, y);
                    for i in 0..107 {
                        let x = (i as f64 + 0.5) / 107.0;
                        let by_spans = spans.iter().any(|&(a, b)| x >= a && x < b);
                        assert_eq!(by_spans, inside_polygons(&polys, x, y), "{kind:?} p={p} ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn shapes_grow_from_the_center_and_cover_the_frame() {
        for kind in [TransitionKind::Star, TransitionKind::Heart, TransitionKind::Hexagon, TransitionKind::Cross] {
            for aspect in [16.0 / 9.0, 9.0 / 16.0, 1.0, 2.35] {
                let early = transition_frame(kind, 0.3, aspect).in_polys.unwrap();
                assert!(inside_polygons(&early, 0.5, 0.5), "{kind:?}: el centro aparece primero");
                assert!(!inside_polygons(&early, 0.01, 0.01), "{kind:?}: las esquinas, después");
                let late = transition_frame(kind, 0.97, aspect).in_polys.unwrap();
                for i in 0..=10 {
                    for j in 0..=10 {
                        let (x, y) = (i as f64 / 10.0, j as f64 / 10.0);
                        assert!(inside_polygons(&late, x.clamp(0.001, 0.999), y.clamp(0.001, 0.999)), "{kind:?} {aspect}: ({x}, {y})");
                    }
                }
            }
        }
        // Valores de referencia (los mismos en src/lib/look.test.ts).
        let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12;
        assert!(close(transition_frame(TransitionKind::Star, 0.4, 16.0 / 9.0).in_polys.unwrap()[0][0], (0.23217430292190383, 0.14855268036953984)));
        assert!(close(transition_frame(TransitionKind::Heart, 0.5, 16.0 / 9.0).in_polys.unwrap()[0][12], (1.0619661148169128, 0.03793897226164933)));
        assert!(close(transition_frame(TransitionKind::Cross, 0.6, 9.0 / 16.0).in_polys.unwrap()[0][3], (3.2130473027946773, 1.1252092999441101)));
    }

    #[test]
    fn capcut_style_transitions_match_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let sw = transition_frame(TransitionKind::SwipeLeft, 0.5, 16.0 / 9.0);
        assert_eq!((sw.out_offset, sw.in_offset), ((-0.5, 0.0), (0.5, 0.0)));
        assert!(near(sw.out_motion_blur.0, 0.1) && sw.out_motion_blur.1 == 0.0 && sw.in_motion_blur == sw.out_motion_blur);
        let gl = transition_frame(TransitionKind::Glitch, 0.3, 16.0 / 9.0);
        assert!(near(gl.in_offset.0, -0.01701787453598047) && near(gl.in_offset.1, 0.0001256461140015889), "{:?}", gl.in_offset);
        assert!(near(gl.in_stretch.0, 0.9934188396602036) && near(gl.in_rgb_split, 0.015));
        assert_eq!((gl.out_opacity, gl.in_opacity), (1.0, 0.0), "corte seco en el centro");
        let sh = transition_frame(TransitionKind::Shake, 0.4, 16.0 / 9.0);
        assert!(near(sh.out_offset.0, 0.02526133823288354) && near(sh.out_offset.1, 0.021352394385651008) && near(sh.out_rotation, -0.014935092467102));
        let bo = transition_frame(TransitionKind::BounceUp, 0.5, 16.0 / 9.0);
        assert!(near(bo.in_offset.1, -0.08769749999999998), "se pasa un poco: {:?}", bo.in_offset);
        let fl = transition_frame(TransitionKind::FlipV, 0.25, 16.0 / 9.0);
        assert!(near(fl.out_stretch.1, std::f64::consts::FRAC_1_SQRT_2) && fl.out_stretch.0 == 1.0 && near(fl.out_scale, 0.925));
        let ll = transition_frame(TransitionKind::LightLeak, 0.25, 16.0 / 9.0);
        assert_eq!(ll.glows.len(), 2);
        assert!(near(ll.glows[0].alpha, 0.675) && near(ll.glows[0].cx, 0.15) && near(ll.glows[1].cx, 0.9));
        let bars = transition_frame(TransitionKind::Bars, 0.5, 16.0 / 9.0).in_polys.unwrap();
        assert_eq!(bars.len(), BARS);
        let t0 = ease_in_out(0.5 / 0.7);
        assert!(near(bars[0][2].1, t0) && near(bars[1][0].1, 1.0 - ease_in_out(0.44 / 0.7)));
        let pz = transition_frame(TransitionKind::PunchZoom, 0.75, 16.0 / 9.0);
        assert!(near(pz.in_scale, 1.25 - 0.25 * 0.875) && near(pz.out_scale, 1.25));
        // Luz: opacidad entera en el centro y cero en el radio.
        let g = Glow { color: (1.0, 1.0, 1.0), alpha: 0.8, cx: 0.5, cy: 0.5, radius: 0.4 };
        assert!(near(g.alpha_at(0.0), 0.8) && near(g.alpha_at(0.2), 0.4) && g.alpha_at(0.5) == 0.0);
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
    fn keyframes_interpolate_like_the_preview() {
        // Los mismos casos están en src/lib/look.test.ts.
        let keys = vec![Key { frame: 10, value: 0.0, ease: Ease::Linear }, Key { frame: 20, value: 1.0, ease: Ease::Smooth }, Key { frame: 30, value: 0.0, ease: Ease::Hold }, Key { frame: 40, value: 5.0, ease: Ease::Linear }];
        assert_eq!(eval_keys(&[], 3.0), None);
        assert_eq!(eval_keys(&keys, 0.0), Some(0.0), "antes del primero");
        assert_eq!(eval_keys(&keys, 15.0), Some(0.5), "lineal");
        assert_eq!(eval_keys(&keys, 20.0), Some(1.0), "en la clave");
        assert!((eval_keys(&keys, 22.5).unwrap() - (1.0 - 4.0 * 0.25f64.powi(3))).abs() < 1e-12, "suave");
        assert_eq!(eval_keys(&keys, 39.0), Some(0.0), "mantener hasta la siguiente");
        assert_eq!(eval_keys(&keys, 50.0), Some(5.0), "después del último");
        let mut look = Look::neutral();
        look.keyframes.scale = vec![Key { frame: 0, value: 1.0, ease: Ease::Linear }, Key { frame: 10, value: 2.0, ease: Ease::Linear }];
        assert_eq!(look.transform_at(5.0).scale, 1.5);
        assert_eq!(look.max_scale(), 2.0);
        assert_eq!(look.opacity_at(5.0), 1.0, "sin claves de opacidad, la fija");
    }

    #[test]
    fn keyframes_shift_rescale_and_normalize() {
        let mut k = Keyframes { x: vec![Key { frame: 30, value: 1.0, ease: Ease::Linear }, Key { frame: 10, value: 0.0, ease: Ease::Linear }, Key { frame: 10, value: 0.5, ease: Ease::Linear }], ..Default::default() };
        k.normalize();
        assert_eq!(k.x.iter().map(|k| (k.frame, k.value)).collect::<Vec<_>>(), vec![(10, 0.5), (30, 1.0)]);
        k.shift(-10);
        assert_eq!(k.x[0].frame, 0);
        k.rescale(0.5);
        assert_eq!(k.x[1].frame, 10);
        let json = serde_json::to_string(&k).unwrap();
        assert_eq!(json, r#"{"x":[{"frame":0,"value":0.5,"ease":"linear"},{"frame":10,"value":1.0,"ease":"linear"}]}"#);
    }

    #[test]
    fn blend_modes_match_the_css_formulas() {
        // Los mismos casos están en src/lib/look.test.ts.
        let (b, s) = (0.8f32, 0.4f32);
        let near = |a: f32, e: f32| (a - e).abs() < 1e-6;
        assert!(near(BlendMode::Multiply.blend(b, s), 0.32));
        assert!(near(BlendMode::Screen.blend(b, s), 0.88));
        assert!(near(BlendMode::Overlay.blend(b, s), 0.76));
        assert!(near(BlendMode::Add.blend(b, s), 1.0));
        assert!(near(BlendMode::Difference.blend(b, s), 0.4));
        assert!(near(BlendMode::SoftLight.blend(0.2, 0.8), 0.2 + 0.6 * (((16.0 * 0.2 - 12.0) * 0.2 + 4.0) * 0.2 - 0.2)));
    }

    #[test]
    fn chroma_key_removes_the_key_color_and_keeps_the_rest() {
        // Los mismos casos están en src/lib/look.test.ts.
        let p = ChromaKey::default().params().unwrap();
        let (_, a) = p.apply([0.0, 1.0, 0.0]);
        assert_eq!(a, 0.0, "verde puro: transparente");
        let (_, a) = p.apply([1.0, 1.0, 1.0]);
        assert_eq!(a, 1.0, "blanco: opaco");
        let (rgb, a) = p.apply([0.8, 0.3, 0.2]);
        assert_eq!(a, 1.0, "piel: opaca");
        assert_eq!(rgb, [0.8, 0.3, 0.2], "sin verde de más, el color no cambia");
        // Un sujeto con reflejo verde pierde parte del verde.
        let (rgb, a) = p.apply([0.5, 0.6, 0.5]);
        assert_eq!(a, 1.0);
        assert!(rgb[1] < 0.6 && rgb[0] > 0.5, "{rgb:?}");
        // En el borde suave, opacidad intermedia: score = 0,55 con lo = 0,6 y soft = 0,1.
        let (_, a) = p.apply([0.2, 0.75, 0.2]);
        assert!((a - 0.5).abs() < 1e-5, "{a}");
        assert!(ChromaKey { color: "#808080".into(), ..Default::default() }.params().is_none(), "un gris no sirve");
    }

    #[test]
    fn reveal_matches_shared_reference_values() {
        // Los mismos casos están en src/lib/look.test.ts.
        let u = |x0: f64, x1: f64, word: u32, line: u32| RevealUnit { x0, x1, y0: line as f64 * 0.5, y1: line as f64 * 0.5 + 0.5, word, line };
        let units = [u(0.0, 0.3, 0, 0), u(0.3, 0.6, 0, 0), u(0.6, 0.8, 0, 0), u(0.8, 1.0, 1, 0), u(0.0, 1.0, 2, 1)];
        assert_eq!(reveal_rects(&units, RevealKind::Typewriter, 0.4).len(), 2);
        assert_eq!(reveal_rects(&units, RevealKind::Words, 0.5).len(), 4);
        assert_eq!(reveal_rects(&units, RevealKind::Lines, 0.5).len(), 4);
        assert_eq!(reveal_rects(&units, RevealKind::Typewriter, 0.0).len(), 0);
        let r = Reveal { kind: RevealKind::Typewriter, frames: 30 };
        assert_eq!(r.progress(29.5), None);
        assert!((r.progress(5.0).unwrap() - 5.5 / 30.0).abs() < 1e-12);
        assert_eq!(Reveal { kind: RevealKind::None, frames: 30 }.progress(5.0), None);
    }

    #[test]
    fn fills_follow_the_css_gradient_geometry() {
        // Los mismos casos están en src/lib/look.test.ts.
        let lin = Fill { kind: FillKind::Linear, angle: 90.0, ..Default::default() };
        assert!((lin.t_at(0.0, 50.0, 200.0, 100.0) - 0.0).abs() < 1e-9, "a la izquierda, el primer color");
        assert!((lin.t_at(100.0, 10.0, 200.0, 100.0) - 0.5).abs() < 1e-9);
        assert!((lin.t_at(200.0, 50.0, 200.0, 100.0) - 1.0).abs() < 1e-9);
        let down = Fill { kind: FillKind::Linear, angle: 180.0, ..Default::default() };
        assert!((down.t_at(100.0, 25.0, 200.0, 100.0) - 0.25).abs() < 1e-9, "180° = de arriba abajo");
        let diag = Fill { kind: FillKind::Linear, angle: 45.0, ..Default::default() };
        assert!((diag.t_at(0.0, 100.0, 200.0, 100.0)).abs() < 1e-9, "la esquina inferior izquierda empieza");
        assert!((diag.t_at(200.0, 0.0, 200.0, 100.0) - 1.0).abs() < 1e-9);
        let rad = Fill { kind: FillKind::Radial, ..Default::default() };
        assert_eq!(rad.t_at(100.0, 50.0, 200.0, 100.0), 0.0);
        assert!((rad.t_at(0.0, 0.0, 200.0, 100.0) - 1.0).abs() < 1e-9);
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
