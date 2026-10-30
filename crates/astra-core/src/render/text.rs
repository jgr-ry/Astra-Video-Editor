//! Rasterizado de textos (títulos y rótulos) con las fuentes incluidas.
//!
//! La vista previa muestra exactamente la imagen que genera esta función (la
//! pide al núcleo como PNG), y la exportación usa la misma: el texto se ve
//! idéntico en el monitor y en el archivo final.
//!
//! Fuentes incluidas (SIL Open Font License 1.1, ver docs/LICENSES.md):
//! Inter, Montserrat, Playfair Display, Oswald, Bebas Neue y Caveat.

use crate::timeline::style::{TextAlign, TextSpec};
use ab_glyph::{point, Font, FontRef, GlyphId, PxScale};

macro_rules! font {
    ($file:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/", $file)) as &[u8]
    };
}

struct Family {
    name: &'static str,
    regular: &'static [u8],
    bold: Option<&'static [u8]>,
    italic: Option<&'static [u8]>,
    bold_italic: Option<&'static [u8]>,
}

const FAMILIES: &[Family] = &[
    Family {
        name: "Inter",
        regular: font!("Inter_400Regular.ttf"),
        bold: Some(font!("Inter_700Bold.ttf")),
        italic: Some(font!("Inter_400Regular_Italic.ttf")),
        bold_italic: Some(font!("Inter_700Bold_Italic.ttf")),
    },
    Family {
        name: "Montserrat",
        regular: font!("Montserrat_400Regular.ttf"),
        bold: Some(font!("Montserrat_700Bold.ttf")),
        italic: Some(font!("Montserrat_400Regular_Italic.ttf")),
        bold_italic: Some(font!("Montserrat_700Bold_Italic.ttf")),
    },
    Family {
        name: "Playfair Display",
        regular: font!("PlayfairDisplay_400Regular.ttf"),
        bold: Some(font!("PlayfairDisplay_700Bold.ttf")),
        italic: Some(font!("PlayfairDisplay_400Regular_Italic.ttf")),
        bold_italic: Some(font!("PlayfairDisplay_700Bold_Italic.ttf")),
    },
    Family { name: "Oswald", regular: font!("Oswald_400Regular.ttf"), bold: Some(font!("Oswald_700Bold.ttf")), italic: None, bold_italic: None },
    Family { name: "Bebas Neue", regular: font!("BebasNeue_400Regular.ttf"), bold: None, italic: None, bold_italic: None },
    Family { name: "Caveat", regular: font!("Caveat_400Regular.ttf"), bold: Some(font!("Caveat_700Bold.ttf")), italic: None, bold_italic: None },
];

/// Familias disponibles, en el orden en que se ofrecen.
pub fn font_families() -> Vec<&'static str> {
    FAMILIES.iter().map(|f| f.name).collect()
}

fn font_data(spec: &TextSpec) -> &'static [u8] {
    let fam = FAMILIES.iter().find(|f| f.name.eq_ignore_ascii_case(&spec.font)).unwrap_or(&FAMILIES[0]);
    match (spec.bold, spec.italic) {
        (true, true) => fam.bold_italic.or(fam.bold).unwrap_or(fam.regular),
        (true, false) => fam.bold.unwrap_or(fam.regular),
        (false, true) => fam.italic.unwrap_or(fam.regular),
        (false, false) => fam.regular,
    }
}

/// Imagen RGBA (sin premultiplicar) del texto, recortada a su caja.
#[derive(Debug, Clone)]
pub struct RenderedText {
    /// Zona de cada carácter (para que el texto aparezca letra a letra).
    pub units: Vec<crate::timeline::style::RevealUnit>,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn parse_hex(c: &str) -> [f32; 3] {
    let v = |i: usize| c.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(255) as f32 / 255.0;
    if c.len() == 7 && c.starts_with('#') {
        [v(1), v(3), v(5)]
    } else {
        [1.0, 1.0, 1.0]
    }
}

struct Mask {
    w: usize,
    h: usize,
    a: Vec<f32>,
}

impl Mask {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, a: vec![0.0; w * h] }
    }
}

/// Desenfoque gaussiano separable de una máscara (bordes recortados a cero).
pub fn blur_mask(a: &mut [f32], w: usize, h: usize, sigma: f32) {
    blur_mask_xy(a, w, h, sigma, sigma);
}

/// Núcleo gaussiano normalizado de desviación `sigma` (vacío si no hace falta desenfocar).
fn gaussian(sigma: f32) -> (i32, Vec<f32>) {
    if sigma < 0.3 {
        return (0, Vec::new());
    }
    let r = (sigma * 3.0).ceil() as i32;
    let kernel: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = kernel.iter().sum();
    (r, kernel.iter().map(|k| k / sum).collect())
}

/// A partir de esta desviación se usan tres pasadas de caja (como hacen los
/// navegadores con `feGaussianBlur`): el coste ya no crece con el radio.
const BOX_SIGMA: f32 = 6.0;

/// Radios de tres desenfoques de caja seguidos que equivalen a una gaussiana de `sigma`.
fn box_radii(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n) / (-4.0 * wl as f32 - 4.0)).round() as i32;
    let mut out = [0usize; 3];
    for (i, r) in out.iter_mut().enumerate() {
        let size = if (i as i32) < m { wl } else { wu };
        *r = ((size.max(1) - 1) / 2) as usize;
    }
    out
}

/// Media móvil de radio `r` a lo largo de una fila o columna (lo de fuera cuenta como 0).
fn box_line(src: &[f32], dst: &mut [f32], r: usize) {
    let n = src.len();
    let norm = 1.0 / (2 * r + 1) as f32;
    let mut acc: f32 = src.iter().take(r.min(n)).sum();
    for i in 0..n {
        if i + r < n {
            acc += src[i + r];
        }
        if i > r {
            acc -= src[i - r - 1];
        }
        dst[i] = acc * norm;
    }
}

fn box_blur_axis(a: &mut [f32], w: usize, h: usize, sigma: f32, horizontal: bool) {
    let radii = box_radii(sigma);
    let (len, count) = if horizontal { (w, h) } else { (h, w) };
    // Margen de ceros con todo el alcance de las tres cajas: lo que la primera pasada
    // deja fuera de la imagen vuelve en las siguientes, como en una gaussiana (y como
    // en el navegador, que recorta el resultado y no cada pasada).
    let pad: usize = radii.iter().sum();
    let mut line = vec![0.0f32; len + 2 * pad];
    let mut tmp = vec![0.0f32; len + 2 * pad];
    for k in 0..count {
        line.fill(0.0);
        for i in 0..len {
            line[pad + i] = if horizontal { a[k * w + i] } else { a[i * w + k] };
        }
        for &r in &radii {
            box_line(&line, &mut tmp, r);
            std::mem::swap(&mut line, &mut tmp);
        }
        for i in 0..len {
            if horizontal {
                a[k * w + i] = line[pad + i];
            } else {
                a[i * w + k] = line[pad + i];
            }
        }
    }
}

/// Desenfoque gaussiano con una desviación distinta en horizontal y en vertical
/// (desenfoque de movimiento, como `feGaussianBlur stdDeviation="x y"` de SVG).
pub fn blur_mask_xy(a: &mut [f32], w: usize, h: usize, sigma_x: f32, sigma_y: f32) {
    if w == 0 || h == 0 {
        return;
    }
    if sigma_x >= BOX_SIGMA || sigma_y >= BOX_SIGMA {
        // Cada eje por su lado: el pequeño, exacto; el grande, con cajas.
        if sigma_x >= BOX_SIGMA {
            box_blur_axis(a, w, h, sigma_x, true);
        } else {
            blur_mask_xy(a, w, h, sigma_x, 0.0);
        }
        if sigma_y >= BOX_SIGMA {
            box_blur_axis(a, w, h, sigma_y, false);
        } else {
            blur_mask_xy(a, w, h, 0.0, sigma_y);
        }
        return;
    }
    let (rx, kx) = gaussian(sigma_x);
    if !kx.is_empty() {
        let mut tmp = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0;
                for (k, kv) in kx.iter().enumerate() {
                    let sx = x as i32 + k as i32 - rx;
                    if sx >= 0 && (sx as usize) < w {
                        acc += a[y * w + sx as usize] * kv;
                    }
                }
                tmp[y * w + x] = acc;
            }
        }
        a.copy_from_slice(&tmp);
    }
    let (ry, ky) = gaussian(sigma_y);
    if !ky.is_empty() {
        let mut tmp = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0;
                for (k, kv) in ky.iter().enumerate() {
                    let sy = y as i32 + k as i32 - ry;
                    if sy >= 0 && (sy as usize) < h {
                        acc += a[sy as usize * w + x] * kv;
                    }
                }
                tmp[y * w + x] = acc;
            }
        }
        a.copy_from_slice(&tmp);
    }
}

/// Dilata la máscara con un disco de radio `r` (contorno del texto).
fn dilate(m: &Mask, r: f32) -> Mask {
    let ri = r.ceil() as i32;
    let mut out = Mask::new(m.w, m.h);
    let offsets: Vec<(i32, i32, f32)> = (-ri..=ri)
        .flat_map(|dy| (-ri..=ri).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            // Borde suavizado: peso parcial en el último píxel del radio.
            let wgt = (r + 0.5 - d).clamp(0.0, 1.0);
            (wgt > 0.0).then_some((dx, dy, wgt))
        })
        .collect();
    for y in 0..m.h as i32 {
        for x in 0..m.w as i32 {
            let mut best = 0.0f32;
            for &(dx, dy, wgt) in &offsets {
                let (sx, sy) = (x + dx, y + dy);
                if sx >= 0 && sy >= 0 && (sx as usize) < m.w && (sy as usize) < m.h {
                    best = best.max(m.a[sy as usize * m.w + sx as usize] * wgt);
                    if best >= 1.0 {
                        break;
                    }
                }
            }
            out.a[y as usize * m.w + x as usize] = best;
        }
    }
    out
}

/// Capa de color con cobertura `alpha`, mezclada «over» sobre `px` (premultiplicado).
fn over(px: &mut [f32; 4], color: [f32; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let ia = 1.0 - alpha;
    for i in 0..3 {
        px[i] = color[i] * alpha + px[i] * ia;
    }
    px[3] = alpha + px[3] * ia;
}

fn rounded_rect_coverage(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    (r + 0.5 - d).clamp(0.0, 1.0) * if x >= x0 - 0.5 && x <= x1 + 0.5 && y >= y0 - 0.5 && y <= y1 + 0.5 { 1.0 } else { 0.0 }
}

/// Glifos de una línea (identificador, x, y) y su anchura.
/// Glifos de una línea (glifo, x, y, posición del lápiz, ¿es un espacio?) y su ancho.
type ShapedLine = (Vec<(GlyphId, f32, f32, f32, bool)>, f32);

/// Dibuja el texto para un cuadro de `frame_height` píxeles de alto.
pub fn render_text(spec: &TextSpec, frame_height: u32) -> RenderedText {
    let data = font_data(spec);
    let font = FontRef::try_from_slice(data).expect("fuente incluida válida");
    let face = rustybuzz::Face::from_slice(data, 0).expect("fuente incluida válida");
    let upem = face.units_per_em() as f32;
    let size = (spec.size as f32 * frame_height as f32).max(1.0);
    let k = size / upem; // unidades de la fuente → píxeles
    let px_scale = PxScale::from(size * font.height_unscaled() / upem);
    let ascent = font.ascent_unscaled() * k;
    let descent = font.descent_unscaled() * k; // negativo
    let spacing = spec.letter_spacing as f32 * size;

    // Maquetación: una línea por salto de línea.
    let content = if spec.content.trim().is_empty() { " " } else { spec.content.as_str() };
    let mut lines: Vec<ShapedLine> = Vec::new();
    for line in content.split('\n') {
        let line = line.trim_end_matches('\r');
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(line);
        let shaped = rustybuzz::shape(&face, &[], buf);
        let mut x = 0.0f32;
        let mut glyphs = Vec::new();
        let n = shaped.len();
        for (i, (info, pos)) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()).enumerate() {
            let space = line.get(info.cluster as usize..).and_then(|t| t.chars().next()).is_some_and(char::is_whitespace);
            glyphs.push((GlyphId(info.glyph_id as u16), x + pos.x_offset as f32 * k, -(pos.y_offset as f32) * k, x, space));
            x += pos.x_advance as f32 * k;
            if i + 1 < n {
                x += spacing;
            }
        }
        lines.push((glyphs, x));
    }
    let line_adv = spec.line_height as f32 * size;
    let block_w = lines.iter().map(|l| l.1).fold(0.0f32, f32::max).max(1.0);
    let block_h = (lines.len() as f32 - 1.0) * line_adv + (ascent - descent);

    let outline = spec.outline as f32 * size;
    let shadow_off = if spec.shadow { 0.045 * size } else { 0.0 };
    let shadow_sigma = if spec.shadow { 0.035 * size } else { 0.0 };
    let margin = outline + shadow_off + shadow_sigma * 3.0 + 2.0;
    let (padx, pady) = if spec.background { (0.35 * size, 0.18 * size) } else { (0.0, 0.0) };
    let w = (block_w + 2.0 * (padx + margin)).ceil() as usize;
    let h = (block_h + 2.0 * (pady + margin)).ceil() as usize;
    let ox = padx + margin;
    let oy = pady + margin;

    // Cobertura del texto.
    let mut fill = Mask::new(w, h);
    for (li, (glyphs, line_w)) in lines.iter().enumerate() {
        let shift = match spec.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (block_w - line_w) / 2.0,
            TextAlign::Right => block_w - line_w,
        };
        let baseline = oy + ascent + li as f32 * line_adv;
        for &(gid, gx, gy, _, _) in glyphs {
            let g = gid.with_scale_and_position(px_scale, point(ox + shift + gx, baseline + gy));
            if let Some(o) = font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|x, y, c| {
                    let (px, py) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        let i = py as usize * w + px as usize;
                        fill.a[i] = (fill.a[i] + c).min(1.0);
                    }
                });
            }
        }
    }
    let stroke = if outline > 0.2 { Some(dilate(&fill, outline)) } else { None };
    let shadow = spec.shadow.then(|| {
        let src = stroke.as_ref().unwrap_or(&fill);
        let mut m = Mask::new(w, h);
        let d = shadow_off.round() as usize;
        for y in d..h {
            for x in d..w {
                m.a[y * w + x] = src.a[(y - d) * w + (x - d)];
            }
        }
        blur_mask(&mut m.a, w, h, shadow_sigma);
        m
    });

    let color = parse_hex(&spec.color);
    let stroke_color = parse_hex(&spec.outline_color);
    let shadow_color = parse_hex(&spec.shadow_color);
    let bg_color = parse_hex(&spec.background_color);
    let bg_alpha = spec.background_opacity.clamp(0.0, 1.0) as f32;
    let radius = 0.15 * size;
    let (bx0, by0, bx1, by1) = (margin, margin, w as f32 - margin, h as f32 - margin);

    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut px = [0.0f32; 4];
            if spec.background {
                let cov = rounded_rect_coverage(x as f32 + 0.5, y as f32 + 0.5, bx0, by0, bx1, by1, radius);
                over(&mut px, bg_color, cov * bg_alpha);
            }
            if let Some(s) = &shadow {
                over(&mut px, shadow_color, s.a[i] * 0.6);
            }
            if let Some(s) = &stroke {
                over(&mut px, stroke_color, s.a[i]);
            }
            over(&mut px, color, fill.a[i]);
            let a = px[3];
            let o = &mut rgba[i * 4..i * 4 + 4];
            if a > 0.0 {
                for c in 0..3 {
                    o[c] = ((px[c] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                o[3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    // Zonas de cada carácter: bandas por línea, divididas por la posición del lápiz.
    let mut units: Vec<crate::timeline::style::RevealUnit> = Vec::new();
    let (fw, fh) = (w as f64, h as f64);
    let nlines = lines.len();
    // Una palabra empieza en cada letra que sigue a un espacio o a un salto de línea.
    let mut word: i64 = -1;
    for (li, (glyphs, line_w)) in lines.iter().enumerate() {
        let shift = match spec.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (block_w - line_w) / 2.0,
            TextAlign::Right => block_w - line_w,
        };
        let baseline = |i: usize| oy + ascent + i as f32 * line_adv;
        let top = if li == 0 { 0.0 } else { ((baseline(li - 1) - descent) + (baseline(li) - ascent)) / 2.0 };
        let bottom = if li + 1 == nlines { h as f32 } else { ((baseline(li) - descent) + (baseline(li + 1) - ascent)) / 2.0 };
        let mut prev_space = true;
        for (i, &(_, _, _, pen, space)) in glyphs.iter().enumerate() {
            if !space && prev_space {
                word += 1;
            }
            prev_space = space;
            let x0 = if i == 0 { 0.0 } else { ox + shift + pen };
            let x1 = glyphs.get(i + 1).map_or(w as f32, |g| ox + shift + g.3);
            units.push(crate::timeline::style::RevealUnit {
                x0: x0 as f64 / fw,
                y0: top as f64 / fh,
                x1: x1 as f64 / fw,
                y1: bottom as f64 / fh,
                word: word.max(0) as u32,
                line: li as u32,
            });
        }
    }
    RenderedText { units, width: w as u32, height: h as u32, rgba }
}

/// Codifica RGBA como PNG (para la vista previa).
pub fn encode_png(img: &RenderedText) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("cabecera PNG");
        writer.write_image_data(&img.rgba).expect("datos PNG");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage(img: &RenderedText) -> usize {
        img.rgba.chunks_exact(4).filter(|p| p[3] > 128).count()
    }

    #[test]
    fn renders_proportionally_to_frame_height() {
        let spec = TextSpec { content: "Hola mundo".into(), shadow: false, ..Default::default() };
        let small = render_text(&spec, 540);
        let big = render_text(&spec, 1080);
        assert!(coverage(&small) > 100);
        let ratio = big.width as f64 / small.width as f64;
        assert!((1.9..2.1).contains(&ratio), "{ratio}");
        // El texto es blanco y opaco en su interior.
        assert!(big.rgba.chunks_exact(4).any(|p| p == [255, 255, 255, 255]));
    }

    #[test]
    fn lines_alignment_outline_and_background() {
        let base = TextSpec { content: "Una línea\nY otra más larga".into(), shadow: false, ..Default::default() };
        let one = render_text(&TextSpec { content: "Una línea".into(), ..base.clone() }, 720);
        let two = render_text(&base, 720);
        assert!(two.height > one.height * 3 / 2);
        let outlined = render_text(&TextSpec { outline: 0.05, outline_color: "#ff0000".into(), ..base.clone() }, 720);
        assert!(outlined.rgba.chunks_exact(4).any(|p| p[0] > 200 && p[1] < 50 && p[3] > 200), "hay contorno rojo");
        let boxed = render_text(&TextSpec { background: true, background_opacity: 1.0, ..base.clone() }, 720);
        // La esquina interior de la caja es negra y opaca.
        let i = ((boxed.height as usize / 2) * boxed.width as usize + 6) * 4;
        assert_eq!(&boxed.rgba[i..i + 4], &[0, 0, 0, 255]);
        for f in font_families() {
            let img = render_text(&TextSpec { font: f.into(), bold: true, italic: true, ..base.clone() }, 360);
            assert!(coverage(&img) > 50, "{f}");
        }
    }

    #[test]
    fn reveal_units_cover_the_image_by_letters_words_and_lines() {
        use crate::timeline::style::{reveal_rects, RevealKind};
        let img = render_text(&TextSpec { content: "Hola mundo\nadiós".into(), shadow: false, ..Default::default() }, 720);
        assert_eq!(img.units.len(), "Hola mundo".len() + "adiós".chars().count());
        // Palabras: «Hola» (con su espacio), «mundo», «adiós»; líneas: 2.
        assert_eq!(img.units.iter().map(|u| u.word).max(), Some(2));
        assert_eq!(img.units[4].word, 0, "el espacio va con la palabra anterior");
        assert_eq!(img.units[5].word, 1);
        assert_eq!(img.units.iter().map(|u| u.line).max(), Some(1));
        // Las zonas cubren la imagen entera: área total = 1.
        let area: f64 = img.units.iter().map(|u| (u.x1 - u.x0) * (u.y1 - u.y0)).sum();
        assert!((area - 1.0).abs() < 1e-6, "{area}");
        // Mitad de las palabras: se ven las dos primeras (⌈0,5 × 3⌉ = 2), solo en la primera línea.
        let r = reveal_rects(&img.units, RevealKind::Words, 0.5);
        assert_eq!(r.len(), "Hola mundo".len());
        assert_eq!(reveal_rects(&img.units, RevealKind::Lines, 0.4).len(), "Hola mundo".len());
        assert_eq!(reveal_rects(&img.units, RevealKind::Typewriter, 0.0).len(), 0);
    }

    #[test]
    fn png_round_trips() {
        let img = render_text(&TextSpec::default(), 200);
        let png = encode_png(&img);
        assert_eq!(&png[1..4], b"PNG");
    }
}

