//! Dibujo de una capa con su aspecto: encuadre, transformación (desplazamiento,
//! escala, giro), opacidad, color, viñeta, máscaras de transición.
//!
//! Equivale a lo que hace la vista previa con CSS (`transform`, `opacity`,
//! `clip-path`) y SVG (`feColorMatrix`, `feGaussianBlur`) sobre cada elemento.

use super::compose::Canvas;
use crate::timeline::style::{polygon_row_spans, BlendMode, ChromaParams, ColorMatrix, Crop, Fit, Polygon};

/// Tamaño (en píxeles del lienzo) del encuadre de un medio de tamaño `src`.
pub fn fit_size(src: (u32, u32), canvas: (u32, u32), fit: Fit) -> (f64, f64) {
    let (sw, sh) = (src.0.max(1) as f64, src.1.max(1) as f64);
    let (cw, ch) = (canvas.0 as f64, canvas.1 as f64);
    match fit {
        Fit::Contain => {
            let s = (cw / sw).min(ch / sh);
            (sw * s, sh * s)
        }
        Fit::Cover => {
            let s = (cw / sw).max(ch / sh);
            (sw * s, sh * s)
        }
        Fit::Stretch => (cw, ch),
    }
}

/// Reparte filas entre varios hilos (las operaciones por píxel son independientes).
fn parallel_rows<F>(data: &mut [u8], row_bytes: usize, f: F)
where
    F: Fn(usize, &mut [u8]) + Sync,
{
    let rows = data.len() / row_bytes.max(1);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8);
    if threads == 1 || rows < 64 {
        for (y, row) in data.chunks_mut(row_bytes).enumerate() {
            f(y, row);
        }
        return;
    }
    let per = rows.div_ceil(threads);
    std::thread::scope(|s| {
        for (i, chunk) in data.chunks_mut(per * row_bytes).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (j, row) in chunk.chunks_mut(row_bytes).enumerate() {
                    f(i * per + j, row);
                }
            });
        }
    });
}

/// Aplica una matriz de color (sRGB) a una imagen RGBA, sin tocar el alfa.
pub fn apply_color(buf: &mut [u8], width: u32, m: &ColorMatrix) {
    // Tablas por coeficiente: 9 consultas y 3 sumas por píxel.
    let mut t = [[[0f32; 256]; 3]; 3];
    for (i, ti) in t.iter_mut().enumerate() {
        for (j, tij) in ti.iter_mut().enumerate() {
            for (v, slot) in tij.iter_mut().enumerate() {
                *slot = m[i][j] as f32 * v as f32;
            }
        }
    }
    let off = [m[0][4] as f32 * 255.0, m[1][4] as f32 * 255.0, m[2][4] as f32 * 255.0];
    parallel_rows(buf, width as usize * 4, |_, row| {
        for px in row.chunks_exact_mut(4) {
            let (r, g, b) = (px[0] as usize, px[1] as usize, px[2] as usize);
            for i in 0..3 {
                let v = t[i][0][r] + t[i][1][g] + t[i][2][b] + off[i];
                px[i] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    });
}

/// Corrección de color de una capa: la matriz de ajustes y, después, las ruedas de color
/// (tablas por canal), en el mismo orden que el filtro de la vista previa.
pub struct Grade {
    matrix: Option<ColorMatrix>,
    wheels: Option<Box<[[u8; 256]; 3]>>,
}

impl Grade {
    pub fn of(c: &crate::timeline::style::ColorAdjust) -> Option<Self> {
        let matrix = c.has_color().then(|| c.matrix());
        let wheels = (!c.wheels.is_neutral()).then(|| {
            let mut t = Box::new([[0u8; 256]; 3]);
            for (ch, table) in t.iter_mut().enumerate() {
                for (v, slot) in table.iter_mut().enumerate() {
                    *slot = (c.wheels.apply(ch, v as f64 / 255.0) * 255.0).round() as u8;
                }
            }
            t
        });
        (matrix.is_some() || wheels.is_some()).then_some(Self { matrix, wheels })
    }

    pub fn apply(&self, buf: &mut [u8], width: u32) {
        if let Some(m) = &self.matrix {
            apply_color(buf, width, m);
        }
        if let Some(t) = &self.wheels {
            parallel_rows(buf, width as usize * 4, |_, row| {
                for px in row.chunks_exact_mut(4) {
                    for c in 0..3 {
                        px[c] = t[c][px[c] as usize];
                    }
                }
            });
        }
    }
}

/// Clave de color: quita el color clave (alfa) y su reflejo en el sujeto.
pub fn apply_chroma(buf: &mut [u8], width: u32, key: &ChromaParams) {
    parallel_rows(buf, width as usize * 4, |_, row| {
        for px in row.chunks_exact_mut(4) {
            let rgb = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0];
            let (out, a) = key.apply(rgb);
            for c in 0..3 {
                px[c] = (out[c] * 255.0).round() as u8;
            }
            px[3] = (px[3] as f32 * a).round() as u8;
        }
    });
}

/// Viñeta como un degradado radial de transparente (50 %) a negro con opacidad
/// `strength` (100 %), con la forma `ellipse farthest-corner` de CSS.
pub fn apply_vignette(buf: &mut [u8], width: u32, height: u32, strength: f64) {
    if strength <= 0.0 {
        return;
    }
    let (w, h) = (width as f64, height as f64);
    let s = strength.clamp(0.0, 1.0) as f32;
    parallel_rows(buf, width as usize * 4, |y, row| {
        let dy = (y as f64 + 0.5 - h / 2.0) / (h / 2.0);
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let dx = (x as f64 + 0.5 - w / 2.0) / (w / 2.0);
            // Radio normalizado respecto a la esquina más lejana (√2 en estas unidades).
            let d = ((dx * dx + dy * dy).sqrt() / std::f64::consts::SQRT_2) as f32;
            let t = ((d - 0.5) / 0.5).clamp(0.0, 1.0);
            let k = 1.0 - s * t;
            for c in px.iter_mut().take(3) {
                *c = (*c as f32 * k).round() as u8;
            }
        }
    });
}

/// Multiplica el alfa por la máscara (coordenadas del propio clip).
pub fn apply_mask(buf: &mut [u8], width: u32, height: u32, mask: &crate::timeline::style::Mask) {
    if mask.is_none() {
        return;
    }
    let (w, h) = (width as f64, height as f64);
    parallel_rows(buf, width as usize * 4, |y, row| {
        let v = (y as f64 + 0.5) / h;
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let a = mask.alpha((x as f64 + 0.5) / w, v);
            px[3] = (px[3] as f64 * a).round() as u8;
        }
    });
}

/// Vuelve transparentes los bordes recortados (fracciones del ancho y del alto).
pub fn apply_crop(buf: &mut [u8], width: u32, height: u32, crop: &Crop) {
    if crop.is_none() {
        return;
    }
    let (w, h) = (width as f64, height as f64);
    let (x0, x1) = (crop.left * w, w - crop.right * w);
    let (y0, y1) = (crop.top * h, h - crop.bottom * h);
    parallel_rows(buf, width as usize * 4, |y, row| {
        let cy = y as f64 + 0.5;
        let out_row = cy < y0 || cy >= y1;
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let cx = x as f64 + 0.5;
            if out_row || cx < x0 || cx >= x1 {
                px[3] = 0;
            }
        }
    });
}

/// Copia en `dst` solo los rectángulos `rects` (fracciones) de `src`; el resto, transparente.
pub fn keep_rects(dst: &mut Vec<u8>, src: &[u8], width: u32, height: u32, rects: &[[f64; 4]]) {
    let (w, h) = (width as usize, height as usize);
    dst.clear();
    dst.resize(src.len(), 0);
    for r in rects {
        let x0 = ((r[0] * w as f64).round().max(0.0) as usize).min(w);
        let x1 = ((r[2] * w as f64).round().max(0.0) as usize).min(w);
        let y0 = ((r[1] * h as f64).round().max(0.0) as usize).min(h);
        let y1 = ((r[3] * h as f64).round().max(0.0) as usize).min(h);
        if x1 <= x0 {
            continue;
        }
        for y in y0..y1 {
            let a = (y * w + x0) * 4;
            let b = (y * w + x1) * 4;
            dst[a..b].copy_from_slice(&src[a..b]);
        }
    }
}

/// Desenfoque gaussiano de una imagen RGBA (en premultiplicado, para no oscurecer bordes).
pub fn blur_rgba(buf: &mut [u8], width: u32, height: u32, sigma: f64) {
    blur_rgba_xy(buf, width, height, sigma, sigma);
}

/// Desenfoque con desviaciones distintas en horizontal y en vertical (en píxeles).
pub fn blur_rgba_xy(buf: &mut [u8], width: u32, height: u32, sigma_x: f64, sigma_y: f64) {
    if sigma_x < 0.3 && sigma_y < 0.3 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let mut planes: Vec<Vec<f32>> = (0..4).map(|_| vec![0.0; w * h]).collect();
    for (i, px) in buf.chunks_exact(4).enumerate() {
        let a = px[3] as f32 / 255.0;
        for c in 0..3 {
            planes[c][i] = px[c] as f32 / 255.0 * a;
        }
        planes[3][i] = a;
    }
    std::thread::scope(|s| {
        for p in planes.iter_mut() {
            s.spawn(move || super::text::blur_mask_xy(p, w, h, sigma_x as f32, sigma_y as f32));
        }
    });
    for (i, px) in buf.chunks_exact_mut(4).enumerate() {
        let a = planes[3][i];
        if a <= 0.0 {
            px.copy_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        for c in 0..3 {
            px[c] = ((planes[c][i] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        px[3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// Separación de los canales de color: el rojo se desplaza `d` píxeles a la
/// izquierda y el azul a la derecha. Se suman en premultiplicado, como los tres
/// planos que compone el filtro SVG de la vista previa.
/// La opacidad es la unión de las tres (`1 − ∏(1 − a)`), como al componer los
/// tres planos con `feComposite` aritmético `k1 = −1, k2 = k3 = 1`: un píxel
/// semitransparente sin desplazar no se vuelve opaco.
pub fn rgb_split(buf: &mut [u8], width: u32, height: u32, d: f64) {
    let d = d.round() as i64;
    if d == 0 {
        return;
    }
    let w = width as i64;
    // El desplazamiento es solo horizontal: cada fila se procesa por separado.
    let _ = height;
    parallel_rows(buf, width as usize * 4, |_, row| {
        let src = row.to_vec();
        let at = |x: i64, c: usize| -> (f32, f32) {
            if x < 0 || x >= w {
                return (0.0, 0.0);
            }
            let i = (x * 4) as usize;
            let a = src[i + 3] as f32 / 255.0;
            (src[i + c] as f32 / 255.0 * a, a)
        };
        for x in 0..w {
            let (r, ar) = at(x + d, 0);
            let (g, ag) = at(x, 1);
            let (b, ab) = at(x - d, 2);
            let a = 1.0 - (1.0 - ar) * (1.0 - ag) * (1.0 - ab);
            let i = (x * 4) as usize;
            if a <= 0.0 {
                row[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            for (c, v) in [r, g, b].into_iter().enumerate() {
                row[i + c] = ((v / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            row[i + 3] = (a * 255.0).round() as u8;
        }
    });
}

/// Suma una luz redonda (fusión «trama») al lienzo: `b + a·c·(1 − b)`, con la
/// opacidad bajando en línea recta desde el centro hasta el radio.
pub fn glow(canvas: &mut Canvas, g: &crate::timeline::style::Glow) {
    if g.alpha <= 0.0 || g.radius <= 0.0 {
        return;
    }
    let (cw, ch) = (canvas.width as f64, canvas.height as f64);
    let (cx, cy) = (g.cx * cw, g.cy * ch);
    let col = [g.color.0 as f32, g.color.1 as f32, g.color.2 as f32];
    let width = canvas.width as usize;
    parallel_rows(&mut canvas.data, width * 4, |y, row| {
        let dy = y as f64 + 0.5 - cy;
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let dx = x as f64 + 0.5 - cx;
            let a = g.alpha_at((dx * dx + dy * dy).sqrt() / ch) as f32;
            if a <= 0.0 {
                continue;
            }
            for c in 0..3 {
                let b = px[c] as f32 / 255.0;
                px[c] = ((b + a * col[c] * (1.0 - b)).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    });
}

/// Voltea una imagen RGBA.
pub fn flip(buf: &mut [u8], width: u32, height: u32, horizontal: bool, vertical: bool) {
    let (w, h) = (width as usize, height as usize);
    if horizontal {
        for row in buf.chunks_exact_mut(w * 4) {
            for x in 0..w / 2 {
                for c in 0..4 {
                    row.swap(x * 4 + c, (w - 1 - x) * 4 + c);
                }
            }
        }
    }
    if vertical {
        for y in 0..h / 2 {
            let (a, b) = buf.split_at_mut((h - 1 - y) * w * 4);
            a[y * w * 4..(y + 1) * w * 4].swap_with_slice(&mut b[..w * 4]);
        }
    }
}

/// Cómo colocar una capa en el lienzo.
#[derive(Debug, Clone, Default)]
pub struct Placement {
    /// Centro de la capa en píxeles del lienzo.
    pub cx: f64,
    pub cy: f64,
    /// Tamaño final (antes de girar) en píxeles del lienzo.
    pub w: f64,
    pub h: f64,
    /// Giro en grados (sentido horario).
    pub rotation: f64,
    pub opacity: f64,
    /// Solo se dibuja dentro de este rectángulo del lienzo (x0, y0, x1, y1).
    pub clip: Option<(f64, f64, f64, f64)>,
    /// Solo dentro de este círculo (cx, cy, r).
    pub circle: Option<(f64, f64, f64)>,
    /// Solo dentro de la unión de estos polígonos (en píxeles del lienzo); vacío = nada.
    pub polys: Option<Vec<Polygon>>,
    /// Borde suave (opacidad en rampa sobre el lienzo).
    pub soft: Option<crate::timeline::style::SoftEdge>,
    /// Modo de fusión con lo que hay debajo.
    pub blend: BlendMode,
}

/// Dibuja `src` (RGBA de `sw`×`sh`) en el lienzo según `p`.
pub fn draw(canvas: &mut Canvas, src: &[u8], sw: u32, sh: u32, p: &Placement) {
    if p.opacity <= 0.0 || p.w <= 0.0 || p.h <= 0.0 {
        return;
    }
    let x0f = p.cx - p.w / 2.0;
    let y0f = p.cy - p.h / 2.0;
    // Atajo: sin giro, sin escalado, en píxel entero y sin máscaras.
    let exact = p.rotation.rem_euclid(360.0) == 0.0
        && (p.w - sw as f64).abs() < 0.01
        && (p.h - sh as f64).abs() < 0.01
        && (x0f - x0f.round()).abs() < 0.01
        && (y0f - y0f.round()).abs() < 0.01
        && p.clip.is_none()
        && p.circle.is_none()
        && p.polys.is_none()
        && p.soft.is_none()
        && p.blend == BlendMode::Normal;
    if exact {
        canvas.draw(src, sw, sh, x0f.round() as i32, y0f.round() as i32, p.opacity as f32);
        return;
    }
    let (sin, cos) = p.rotation.to_radians().sin_cos();
    let (hw, hh) = (p.w / 2.0, p.h / 2.0);
    // Caja envolvente del rectángulo girado.
    let ex = hw * cos.abs() + hh * sin.abs();
    let ey = hw * sin.abs() + hh * cos.abs();
    let (cw, ch) = (canvas.width as f64, canvas.height as f64);
    let mut bx0 = (p.cx - ex).floor().max(0.0);
    let mut by0 = (p.cy - ey).floor().max(0.0);
    let mut bx1 = (p.cx + ex).ceil().min(cw);
    let mut by1 = (p.cy + ey).ceil().min(ch);
    if let Some((cx0, cy0, cx1, cy1)) = p.clip {
        bx0 = bx0.max(cx0.floor());
        by0 = by0.max(cy0.floor());
        bx1 = bx1.min(cx1.ceil());
        by1 = by1.min(cy1.ceil());
    }
    if let Some(polys) = &p.polys {
        // Caja envolvente de los polígonos.
        let pts = polys.iter().flatten();
        let (mut px0, mut py0, mut px1, mut py1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in pts {
            px0 = px0.min(x);
            py0 = py0.min(y);
            px1 = px1.max(x);
            py1 = py1.max(y);
        }
        bx0 = bx0.max(px0.floor());
        by0 = by0.max(py0.floor());
        bx1 = bx1.min(px1.ceil());
        by1 = by1.min(py1.ceil());
    }
    if bx1 <= bx0 || by1 <= by0 {
        return;
    }
    let sx_scale = sw as f64 / p.w;
    let sy_scale = sh as f64 / p.h;
    let op = p.opacity.clamp(0.0, 1.0) as f32;
    let (bx0, by0, bx1, by1) = (bx0 as usize, by0 as usize, bx1 as usize, by1 as usize);
    let width = canvas.width as usize;
    let sample = |x: f64, y: f64| -> [f32; 4] {
        // Bilineal con bordes transparentes (como el navegador al escalar).
        let fx = x - 0.5;
        let fy = y - 0.5;
        let x0 = fx.floor();
        let y0 = fy.floor();
        let (tx, ty) = ((fx - x0) as f32, (fy - y0) as f32);
        let mut acc = [0f32; 4];
        for (dy, wy) in [(0, 1.0 - ty), (1, ty)] {
            for (dx, wx) in [(0, 1.0 - tx), (1, tx)] {
                let (ix, iy) = (x0 as i64 + dx, y0 as i64 + dy);
                if ix < 0 || iy < 0 || ix >= sw as i64 || iy >= sh as i64 {
                    continue;
                }
                let i = (iy as usize * sw as usize + ix as usize) * 4;
                let wgt = wx * wy;
                let a = src[i + 3] as f32 / 255.0 * wgt;
                acc[0] += src[i] as f32 * a;
                acc[1] += src[i + 1] as f32 * a;
                acc[2] += src[i + 2] as f32 * a;
                acc[3] += a;
            }
        }
        acc
    };
    let rows = &mut canvas.data[by0 * width * 4..by1 * width * 4];
    parallel_rows(rows, width * 4, |ry, row| {
        let y = by0 + ry;
        let py = y as f64 + 0.5 - p.cy;
        // Tramos de la fila dentro de los polígonos (una vez por fila, no por píxel).
        let spans = p.polys.as_ref().map(|polys| polygon_row_spans(polys, y as f64 + 0.5));
        if spans.as_ref().is_some_and(|s| s.is_empty()) {
            return;
        }
        for x in bx0..bx1 {
            let px = x as f64 + 0.5 - p.cx;
            if let Some((ccx, ccy, r)) = p.circle {
                let (dx, dy) = (x as f64 + 0.5 - ccx, y as f64 + 0.5 - ccy);
                if dx * dx + dy * dy > r * r {
                    continue;
                }
            }
            if let Some((cx0, cy0, cx1, cy1)) = p.clip {
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                if fx < cx0 || fx >= cx1 || fy < cy0 || fy >= cy1 {
                    continue;
                }
            }
            if let Some(spans) = &spans {
                let fx = x as f64 + 0.5;
                if !spans.iter().any(|&(a, b)| fx >= a && fx < b) {
                    continue;
                }
            }
            // Coordenadas locales (giro inverso) → píxel de origen.
            let lx = px * cos + py * sin;
            let ly = -px * sin + py * cos;
            if lx < -hw - 1.0 || lx > hw + 1.0 || ly < -hh - 1.0 || ly > hh + 1.0 {
                continue;
            }
            let s = sample((lx + hw) * sx_scale, (ly + hh) * sy_scale);
            let a = match &p.soft {
                Some(soft) => s[3] * op * soft.alpha(x as f64 + 0.5, y as f64 + 0.5, cw, ch) as f32,
                None => s[3] * op,
            };
            if a <= 0.0 {
                continue;
            }
            let d = &mut row[x * 4..x * 4 + 4];
            let ia = 1.0 - a;
            let inv = if s[3] > 0.0 { 1.0 / s[3] } else { 0.0 };
            match p.blend {
                BlendMode::Normal => {
                    for c in 0..3 {
                        let v = s[c] * inv * a + d[c] as f32 * ia;
                        d[c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
                // Suma (`plus-lighter`): fondo + capa × opacidad.
                BlendMode::Add => {
                    for c in 0..3 {
                        let v = d[c] as f32 + s[c] * inv * a;
                        d[c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
                mode => {
                    // El fondo es opaco: resultado = mezcla × opacidad + fondo × (1 − opacidad).
                    for c in 0..3 {
                        let b = d[c] as f32 / 255.0;
                        let m = mode.blend(b, (s[c] * inv / 255.0).clamp(0.0, 1.0));
                        let v = (m * a + b * ia) * 255.0;
                        d[c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
            d[3] = 255;
        }
    });
}

/// Cubre todo el lienzo con un color (0–1) y opacidad (fundidos a negro o blanco).
pub fn fill(canvas: &mut Canvas, color: f64, alpha: f64) {
    if alpha <= 0.0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0) as f32;
    let c = color.clamp(0.0, 1.0) as f32 * 255.0;
    let width = canvas.width as usize;
    parallel_rows(&mut canvas.data, width * 4, |_, row| {
        for px in row.chunks_exact_mut(4) {
            for v in px.iter_mut().take(3) {
                *v = (c * a + *v as f32 * (1.0 - a)).round() as u8;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_split_moves_red_left_and_blue_right() {
        // Una columna blanca en x = 2 de una imagen negra de 5×1.
        let mut px: Vec<u8> = (0..5).flat_map(|x| if x == 2 { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).collect();
        rgb_split(&mut px, 5, 1, 1.0);
        let at = |x: usize| [px[x * 4], px[x * 4 + 1], px[x * 4 + 2]];
        assert_eq!(at(1), [255, 0, 0], "el rojo, a la izquierda");
        assert_eq!(at(2), [0, 255, 0]);
        assert_eq!(at(3), [0, 0, 255], "el azul, a la derecha");
        // Un blanco semitransparente uniforme no se vuelve opaco (como el filtro SVG:
        // opacidad unión, y sobre negro se ve igual de claro).
        let mut soft: Vec<u8> = (0..5).flat_map(|_| [255, 255, 255, 85]).collect();
        rgb_split(&mut soft, 5, 1, 1.0);
        let (c, a) = (soft[8] as f64, soft[11] as f64);
        assert!(a < 255.0 && a > 85.0, "{a}");
        assert!((c * a / 255.0 - 85.0).abs() < 2.0, "{c} {a}");
    }

    #[test]
    fn large_blurs_use_boxes_and_still_look_gaussian() {
        // Desviación 20: la media y el pico de un punto difuminado, como la gaussiana.
        let (w, h) = (161usize, 1usize);
        let mut a = vec![0.0f32; w];
        a[80] = 1.0;
        super::super::text::blur_mask_xy(&mut a, w, h, 20.0, 0.0);
        let sum: f32 = a.iter().sum();
        assert!((sum - 1.0).abs() < 0.01, "conserva la energía: {sum}");
        let peak = 1.0 / (20.0 * (2.0 * std::f32::consts::PI).sqrt());
        assert!((a[80] - peak).abs() / peak < 0.12, "pico {} frente a {peak}", a[80]);
        assert!(a[80 + 40] < a[80] * 0.2 && a[80 + 40] > 0.0, "a 2σ ya es poco");
        // En el borde de una imagen opaca la opacidad queda a la mitad, como con la
        // gaussiana (lo que una pasada saca fuera vuelve en las siguientes).
        let mut a = vec![1.0f32; 200];
        super::super::text::blur_mask_xy(&mut a, 200, 1, 20.0, 0.0);
        assert!((a[199] - 0.5).abs() < 0.03 && (a[0] - 0.5).abs() < 0.03, "borde {} {}", a[0], a[199]);
        assert!((a[100] - 1.0).abs() < 0.01);
    }

    #[test]
    fn glows_screen_onto_the_canvas() {
        let mut c = Canvas::new(10, 10);
        for p in c.data.chunks_exact_mut(4) {
            p.copy_from_slice(&[128, 0, 255, 255]);
        }
        let g = crate::timeline::style::Glow { color: (1.0, 0.5, 0.0), alpha: 1.0, cx: 0.55, cy: 0.55, radius: 10.0 };
        glow(&mut c, &g);
        // En el centro (5, 5): b + a·c·(1 − b).
        let i = (5 * 10 + 5) * 4;
        let b = 128.0 / 255.0;
        assert_eq!(c.data[i], ((b + (1.0 - b)) * 255.0f64).round() as u8);
        assert_eq!(c.data[i + 1], (0.5f64 * 255.0).round() as u8);
        assert_eq!(c.data[i + 2], 255, "el blanco no se pasa");
    }

    #[test]
    fn directional_blur_only_spreads_along_its_axis() {
        // Un punto blanco en el centro de una imagen negra de 21×21.
        let mut px = vec![0u8; 21 * 21 * 4];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        let c = (10 * 21 + 10) * 4;
        px[c..c + 3].copy_from_slice(&[255, 255, 255]);
        blur_rgba_xy(&mut px, 21, 21, 3.0, 0.0);
        assert!(px[(10 * 21 + 13) * 4] > 0, "se extiende en horizontal");
        assert_eq!(px[(13 * 21 + 10) * 4], 0, "no en vertical");
    }
    use crate::timeline::style::ColorAdjust;

    fn at(c: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * c.width + x) * 4) as usize;
        c.data[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn fit_modes() {
        assert_eq!(fit_size((1000, 1000), (1920, 1080), Fit::Contain), (1080.0, 1080.0));
        assert_eq!(fit_size((1000, 1000), (1920, 1080), Fit::Cover), (1920.0, 1920.0));
        assert_eq!(fit_size((1000, 1000), (1920, 1080), Fit::Stretch), (1920.0, 1080.0));
    }

    #[test]
    fn scaled_rotated_and_masked_drawing() {
        let white = [255u8; 4].repeat(4);
        // Imagen de 2×2 ampliada a 4×4 centrada en un lienzo de 8×8.
        let mut c = Canvas::new(8, 8);
        draw(&mut c, &white, 2, 2, &Placement { cx: 4.0, cy: 4.0, w: 4.0, h: 4.0, rotation: 0.0, opacity: 1.0, ..Default::default() });
        assert_eq!(at(&c, 4, 4), [255, 255, 255, 255]);
        assert_eq!(at(&c, 1, 1), [0, 0, 0, 255]);
        // Girada 90° sigue cubriendo el centro.
        let mut c = Canvas::new(8, 8);
        draw(&mut c, &white, 2, 2, &Placement { cx: 4.0, cy: 4.0, w: 6.0, h: 2.0, rotation: 90.0, opacity: 1.0, ..Default::default() });
        assert_eq!(at(&c, 4, 2)[0], 255, "en vertical tras girar");
        assert_eq!(at(&c, 1, 4)[0], 0);
        // Máscara de cortinilla: solo la mitad izquierda.
        let mut c = Canvas::new(8, 8);
        draw(&mut c, &white, 2, 2, &Placement { cx: 4.0, cy: 4.0, w: 8.0, h: 8.0, rotation: 0.0, opacity: 0.5, clip: Some((0.0, 0.0, 4.0, 8.0)), ..Default::default() });
        assert_eq!(at(&c, 2, 4)[0], 128);
        assert_eq!(at(&c, 6, 4)[0], 0);
        // Polígono triangular (cortinilla diagonal): la esquina superior izquierda sí, la opuesta no.
        let mut c = Canvas::new(8, 8);
        let tri = vec![vec![(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]];
        draw(&mut c, &white, 2, 2, &Placement { cx: 4.0, cy: 4.0, w: 8.0, h: 8.0, opacity: 1.0, polys: Some(tri), ..Default::default() });
        assert_eq!(at(&c, 3, 3)[0], 255);
        assert_eq!(at(&c, 6, 6)[0], 0);
        // Sin polígonos que cubrir, no se dibuja nada.
        let mut c = Canvas::new(8, 8);
        draw(&mut c, &white, 2, 2, &Placement { cx: 4.0, cy: 4.0, w: 8.0, h: 8.0, opacity: 1.0, polys: Some(vec![]), ..Default::default() });
        assert_eq!(at(&c, 4, 4)[0], 0);
        // Borde suave: opaco a la izquierda, transparente a la derecha y medio en medio.
        let mut c = Canvas::new(8, 8);
        let soft = crate::timeline::style::SoftEdge::Linear { angle: 90.0, from: 0.25, to: 0.75 };
        let big = vec![255u8; 8 * 8 * 4];
        draw(&mut c, &big, 8, 8, &Placement { cx: 4.0, cy: 4.0, w: 8.0, h: 8.0, opacity: 1.0, soft: Some(soft), ..Default::default() });
        assert_eq!(at(&c, 0, 4)[0], 255);
        assert_eq!(at(&c, 7, 4)[0], 0);
        let mid = at(&c, 3, 4)[0] as i32;
        assert!((mid - (255.0 * soft.alpha(3.5, 4.0, 8.0, 8.0)).round() as i32).abs() <= 1, "{mid}");
        // Multiplicar: blanco sobre gris deja el gris; negro lo oscurece del todo.
        let mut c = Canvas::new(2, 1);
        fill(&mut c, 0.5, 1.0);
        let px = vec![255u8, 255, 255, 255, 0, 0, 0, 255];
        draw(&mut c, &px, 2, 1, &Placement { cx: 1.0, cy: 0.5, w: 2.0, h: 1.0, opacity: 1.0, blend: BlendMode::Multiply, ..Default::default() });
        assert_eq!((at(&c, 0, 0)[0], at(&c, 1, 0)[0]), (128, 0));
    }

    #[test]
    fn color_vignette_flip_and_fill() {
        let mut px = vec![200u8, 100, 50, 255];
        apply_color(&mut px, 1, &ColorAdjust { saturation: 0.0, ..Default::default() }.matrix());
        assert!(px[0] == px[1] && px[1] == px[2], "{px:?}");
        let mut img = [255u8; 4 * 9].to_vec();
        apply_vignette(&mut img, 3, 3, 1.0);
        assert_eq!(&img[16..20], &[255, 255, 255, 255], "el centro no cambia");
        assert!(img[0] < 200, "las esquinas se oscurecen");
        let mut row = vec![1u8, 0, 0, 255, 2, 0, 0, 255];
        flip(&mut row, 2, 1, true, false);
        assert_eq!((row[0], row[4]), (2, 1));
        let mut c = Canvas::new(1, 1);
        fill(&mut c, 1.0, 0.5);
        assert_eq!(at(&c, 0, 0)[0], 128);
    }
}
