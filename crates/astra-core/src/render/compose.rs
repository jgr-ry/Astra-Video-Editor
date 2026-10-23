//! Composición de capas sobre un lienzo RGBA de 8 bits.
//!
//! Misma regla que el navegador al dibujar los elementos del monitor de
//! programa: fondo negro y cada capa encima con mezcla «over» en sRGB.

/// Lienzo RGBA, fila a fila, sin relleno entre filas.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let mut c = Self { width, height, data: vec![0; width as usize * height as usize * 4] };
        c.clear();
        c
    }

    /// Reutiliza un búfer existente (evita reservar 8 MB por fotograma).
    pub fn from_buffer(width: u32, height: u32, mut data: Vec<u8>) -> Self {
        data.resize(width as usize * height as usize * 4, 0);
        let mut c = Self { width, height, data };
        c.clear();
        c
    }

    /// Negro opaco.
    pub fn clear(&mut self) {
        for px in self.data.chunks_exact_mut(4) {
            px.copy_from_slice(&[0, 0, 0, 255]);
        }
    }

    /// Dibuja una imagen RGBA de `w`×`h` con su esquina en `(x, y)`, recortando
    /// lo que quede fuera. `opacity` multiplica el alfa de la imagen.
    pub fn draw(&mut self, src: &[u8], w: u32, h: u32, x: i32, y: i32, opacity: f32) {
        debug_assert_eq!(src.len(), w as usize * h as usize * 4);
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w as i32).min(self.width as i32);
        let y1 = (y + h as i32).min(self.height as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let op = (opacity * 255.0).round() as u32;
        let cols = (x1 - x0) as usize;
        for row in y0..y1 {
            let sy = (row - y) as usize;
            let sx = (x0 - x) as usize;
            let s = &src[(sy * w as usize + sx) * 4..(sy * w as usize + sx + cols) * 4];
            let d0 = (row as usize * self.width as usize + x0 as usize) * 4;
            let d = &mut self.data[d0..d0 + cols * 4];
            if op == 255 {
                for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                    let a = sp[3] as u32;
                    if a == 255 {
                        dp[..3].copy_from_slice(&sp[..3]);
                    } else if a != 0 {
                        blend(dp, sp, a);
                    }
                }
            } else {
                for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                    let a = (sp[3] as u32 * op + 127) / 255;
                    if a != 0 {
                        blend(dp, sp, a);
                    }
                }
            }
        }
    }
}

#[inline]
fn blend(dp: &mut [u8], sp: &[u8], a: u32) {
    let ia = 255 - a;
    for i in 0..3 {
        dp[i] = ((sp[i] as u32 * a + dp[i] as u32 * ia + 127) / 255) as u8;
    }
    dp[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(c: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * c.width + x) * 4) as usize;
        c.data[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn opaque_layers_replace_and_clip_at_edges() {
        let mut c = Canvas::new(4, 3);
        assert_eq!(px(&c, 0, 0), [0, 0, 0, 255]);
        let red = [255u8, 0, 0, 255].repeat(4);
        c.draw(&red, 2, 2, 3, 2, 1.0); // solo cabe el píxel (3,2)
        assert_eq!(px(&c, 3, 2), [255, 0, 0, 255]);
        assert_eq!(px(&c, 2, 2), [0, 0, 0, 255]);
        c.draw(&red, 2, 2, -1, -1, 1.0); // solo cabe (0,0)
        assert_eq!(px(&c, 0, 0), [255, 0, 0, 255]);
        assert_eq!(px(&c, 1, 0), [0, 0, 0, 255]);
    }

    #[test]
    fn transparency_and_opacity_blend_over_black() {
        let mut c = Canvas::new(2, 1);
        c.draw(&[255, 255, 255, 128, 255, 255, 255, 0], 2, 1, 0, 0, 1.0);
        assert_eq!(px(&c, 0, 0), [128, 128, 128, 255]);
        assert_eq!(px(&c, 1, 0), [0, 0, 0, 255]);
        let mut c = Canvas::new(1, 1);
        c.draw(&[200, 100, 50, 255], 1, 1, 0, 0, 0.5);
        assert_eq!(px(&c, 0, 0), [100, 50, 25, 255]);
    }
}
