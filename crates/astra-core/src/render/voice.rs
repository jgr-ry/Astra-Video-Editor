//! Efectos de voz de la exportación: eco (retardos) y reverberación (convolución con
//! la respuesta al impulso de `VoiceFx::reverb_ir`), los mismos que la vista previa
//! hace con Web Audio (`DelayNode` y `ConvolverNode`).
//!
//! La convolución es por bloques en el dominio de la frecuencia (solapar y guardar con
//! la respuesta partida en trozos), así una sala de 2,6 s no cuesta millones de
//! multiplicaciones por muestra. La salida va alineada con la entrada: cada muestra que
//! entra sale una vez, con el eco o la sala sumados.

use crate::timeline::style::VoiceFx;

/// FFT compleja en el sitio (radix 2, `re`/`im` de longitud potencia de 2).
fn fft(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * std::f64::consts::PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let (ws, wc) = ang.sin_cos();
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
    if inverse {
        let k = 1.0 / n as f64;
        re.iter_mut().for_each(|v| *v *= k);
        im.iter_mut().for_each(|v| *v *= k);
    }
}

const BLOCK: usize = 1024;

/// Convolución por bloques de un canal.
struct Convolver {
    /// Trozos de la respuesta al impulso ya transformados (2·BLOCK puntos).
    parts: Vec<(Vec<f64>, Vec<f64>)>,
    /// Espectros de los últimos bloques de entrada (el más reciente primero).
    history: std::collections::VecDeque<(Vec<f64>, Vec<f64>)>,
    /// Bloque anterior de entrada (la mitad «guardada» de solapar y guardar).
    prev: Vec<f64>,
}

impl Convolver {
    fn new(ir: &[f32]) -> Self {
        let parts = ir
            .chunks(BLOCK)
            .map(|chunk| {
                let mut re = vec![0.0; 2 * BLOCK];
                let mut im = vec![0.0; 2 * BLOCK];
                for (i, v) in chunk.iter().enumerate() {
                    re[i] = *v as f64;
                }
                fft(&mut re, &mut im, false);
                (re, im)
            })
            .collect();
        Self { parts, history: Default::default(), prev: vec![0.0; BLOCK] }
    }

    /// Convoluciona un bloque completo (`BLOCK` muestras) y devuelve la parte húmeda.
    fn block(&mut self, input: &[f64]) -> Vec<f64> {
        let mut re = vec![0.0; 2 * BLOCK];
        let mut im = vec![0.0; 2 * BLOCK];
        re[..BLOCK].copy_from_slice(&self.prev);
        re[BLOCK..].copy_from_slice(input);
        self.prev.copy_from_slice(input);
        fft(&mut re, &mut im, false);
        self.history.push_front((re, im));
        self.history.truncate(self.parts.len());
        let mut acc_re = vec![0.0; 2 * BLOCK];
        let mut acc_im = vec![0.0; 2 * BLOCK];
        for ((xr, xi), (hr, hi)) in self.history.iter().zip(&self.parts) {
            for k in 0..2 * BLOCK {
                acc_re[k] += xr[k] * hr[k] - xi[k] * hi[k];
                acc_im[k] += xr[k] * hi[k] + xi[k] * hr[k];
            }
        }
        fft(&mut acc_re, &mut acc_im, true);
        // Solapar y guardar: la segunda mitad es la convolución lineal del bloque actual.
        acc_re[BLOCK..].to_vec()
    }
}

/// Efecto de voz en marcha, con su estado (las muestras llegan a trozos).
pub struct VoiceChain {
    channels: usize,
    /// Eco: (retardo en muestras, ganancia) y la línea de retardo de cada canal.
    taps: Vec<(usize, f32)>,
    delay: Vec<std::collections::VecDeque<f32>>,
    /// Reverberación: un convolucionador por canal y las muestras pendientes de bloque.
    conv: Vec<Convolver>,
    pending: Vec<Vec<f64>>,
}

impl VoiceChain {
    pub fn new(fx: VoiceFx, sample_rate: f64, channels: usize) -> Option<Self> {
        let channels = channels.max(1);
        let taps: Vec<(usize, f32)> = fx.echo_taps().iter().map(|&(d, g)| ((d * sample_rate).round() as usize, g as f32)).collect();
        let ir = fx.reverb_ir(sample_rate);
        if taps.is_empty() && ir.is_empty() {
            return None;
        }
        let longest = taps.iter().map(|t| t.0).max().unwrap_or(0);
        Some(Self {
            channels,
            delay: (0..channels).map(|_| std::iter::repeat_n(0.0, longest).collect()).collect(),
            taps,
            conv: if ir.is_empty() { Vec::new() } else { (0..channels).map(|_| Convolver::new(&ir)).collect() },
            pending: vec![Vec::new(); channels],
        })
    }

    /// Aplica el efecto a muestras intercaladas. Con reverberación, la salida va por
    /// bloques: puede devolver menos muestras de las que entran (las demás salen en la
    /// llamada siguiente o en `finish`).
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        let ch = self.channels;
        let mut buf = input.to_vec();
        if !self.taps.is_empty() {
            for frame in buf.chunks_exact_mut(ch) {
                for (c, v) in frame.iter_mut().enumerate() {
                    let line = &mut self.delay[c];
                    let x = *v;
                    // La línea guarda las últimas muestras: la más antigua delante.
                    let n = line.len();
                    let mut wet = 0.0;
                    for &(d, g) in &self.taps {
                        wet += line[n - d] * g;
                    }
                    line.pop_front();
                    line.push_back(x);
                    *v = x + wet;
                }
            }
        }
        if self.conv.is_empty() {
            return buf;
        }
        for frame in buf.chunks_exact(ch) {
            for (c, v) in frame.iter().enumerate() {
                self.pending[c].push(*v as f64);
            }
        }
        self.drain(false)
    }

    /// Lo que queda pendiente (el último bloque, incompleto), sin la cola de la sala:
    /// sale tantas muestras como entraron.
    pub fn finish(&mut self) -> Vec<f32> {
        if self.conv.is_empty() {
            return Vec::new();
        }
        self.drain(true)
    }

    fn drain(&mut self, last: bool) -> Vec<f32> {
        let ch = self.channels;
        let mut out = Vec::new();
        while self.pending[0].len() >= BLOCK || (last && !self.pending[0].is_empty()) {
            let n = self.pending[0].len().min(BLOCK);
            let mut blocks = Vec::with_capacity(ch);
            for c in 0..ch {
                let mut block: Vec<f64> = self.pending[c].drain(..n).collect();
                block.resize(BLOCK, 0.0);
                let wet = self.conv[c].block(&block);
                blocks.push((block, wet));
            }
            for i in 0..n {
                for (dry, wet) in &blocks {
                    out.push((dry[i] + wet[i]) as f32);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_round_trip_and_known_spectrum() {
        let mut re: Vec<f64> = (0..16).map(|i| (i as f64 * 0.7).sin()).collect();
        let orig = re.clone();
        let mut im = vec![0.0; 16];
        fft(&mut re, &mut im, false);
        fft(&mut re, &mut im, true);
        assert!(re.iter().zip(&orig).all(|(a, b)| (a - b).abs() < 1e-12));
        // Un impulso tiene un espectro plano.
        let mut re = vec![0.0; 8];
        re[0] = 1.0;
        let mut im = vec![0.0; 8];
        fft(&mut re, &mut im, false);
        assert!(re.iter().all(|v| (v - 1.0).abs() < 1e-12) && im.iter().all(|v| v.abs() < 1e-12));
    }

    #[test]
    fn an_impulse_comes_out_as_the_room_response() {
        let sr = 8_000.0;
        let ir = VoiceFx::Hall.reverb_ir(sr);
        let mut v = VoiceChain::new(VoiceFx::Hall, sr, 2).unwrap();
        // Impulso en la muestra 100, en trozos irregulares.
        let n = 30_000;
        let mut input = vec![0.0f32; n * 2];
        input[200] = 1.0;
        input[201] = 0.5;
        let mut out = Vec::new();
        for chunk in input.chunks(2 * 777) {
            out.extend(v.process(chunk));
        }
        out.extend(v.finish());
        assert_eq!(out.len(), input.len(), "sale una muestra por cada una que entra");
        for i in (0..n).step_by(37) {
            let want = if i == 100 { 1.0 } else { 0.0 } + if i >= 100 && i - 100 < ir.len() { ir[i - 100] as f64 } else { 0.0 };
            assert!((out[i * 2] as f64 - want).abs() < 1e-5, "muestra {i}: {} frente a {want}", out[i * 2]);
            assert!((out[i * 2 + 1] as f64 - want * 0.5).abs() < 1e-5);
        }
    }

    #[test]
    fn echo_repeats_three_times_and_fades() {
        let sr = 1000.0;
        let mut v = VoiceChain::new(VoiceFx::Echo, sr, 1).unwrap();
        let mut input = vec![0.0f32; 1000];
        input[10] = 1.0;
        let out: Vec<f32> = input.chunks(97).flat_map(|c| v.process(c)).collect();
        assert_eq!(out[10], 1.0);
        assert!((out[290] - 0.45).abs() < 1e-6 && (out[570] - 0.2).abs() < 1e-6 && (out[850] - 0.09).abs() < 1e-6);
        assert!(out.iter().enumerate().all(|(i, v)| [10, 290, 570, 850].contains(&i) || *v == 0.0));
    }
}
