//! Análisis automático con FFmpeg, todo en el equipo: sonoridad (para
//! normalizar), silencios (para quitarlos), ruido de fondo (para limpiarlo) y
//! cambios de plano (para dividir).

use crate::cancel::CancelToken;
use crate::ffmpeg::{run, FfmpegTools};
use crate::Result;
use std::path::Path;
use std::time::Duration;

fn window_args(start_us: i64, dur_us: i64) -> [String; 4] {
    ["-ss".into(), format!("{:.6}", start_us.max(0) as f64 / 1e6), "-t".into(), format!("{:.6}", dur_us.max(1) as f64 / 1e6)]
}

fn timeout_for(dur_us: i64) -> Duration {
    Duration::from_secs_f64(dur_us as f64 / 1e6 * 2.0 + 120.0)
}

/// Sonoridad integrada (LUFS, EBU R128) de un tramo, o `None` si es silencio.
pub fn loudness(tools: &FfmpegTools, path: &Path, start_us: i64, dur_us: i64, cancel: &CancelToken) -> Result<Option<f64>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-nostdin"]);
    let [a, b, c, d] = window_args(start_us, dur_us);
    cmd.args([a, b]).arg("-i").arg(path).args([c, d]);
    cmd.args(["-vn", "-sn", "-dn", "-af", "loudnorm=print_format=json", "-f", "null", "-"]);
    let out = run(&mut cmd, cancel, timeout_for(dur_us))?;
    Ok(parse_loudnorm(&String::from_utf8_lossy(&out.stderr)))
}

pub fn parse_loudnorm(stderr: &str) -> Option<f64> {
    let i = stderr.rfind("\"input_i\"")?;
    let rest = &stderr[i + 9..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    let v: f64 = rest[start..end].trim().parse().ok()?;
    (v.is_finite() && v > -70.0).then_some(v)
}

/// Tramos de silencio `(inicio, fin)` en segundos desde el inicio del tramo analizado.
pub fn silences(tools: &FfmpegTools, path: &Path, start_us: i64, dur_us: i64, threshold_db: f64, min_s: f64, cancel: &CancelToken) -> Result<Vec<(f64, f64)>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-nostdin"]);
    let [a, b, c, d] = window_args(start_us, dur_us);
    cmd.args([a, b]).arg("-i").arg(path).args([c, d]);
    cmd.args(["-vn", "-sn", "-dn", "-af", &format!("silencedetect=noise={threshold_db}dB:d={min_s}"), "-f", "null", "-"]);
    let out = run(&mut cmd, cancel, timeout_for(dur_us))?;
    Ok(parse_silences(&String::from_utf8_lossy(&out.stderr), dur_us as f64 / 1e6))
}

pub fn parse_silences(stderr: &str, total_s: f64) -> Vec<(f64, f64)> {
    let num_after = |line: &str, key: &str| -> Option<f64> {
        let i = line.find(key)? + key.len();
        line[i..].split_whitespace().next()?.trim_end_matches('|').parse().ok()
    };
    let mut out = Vec::new();
    let mut open: Option<f64> = None;
    for line in stderr.lines() {
        if let Some(s) = num_after(line, "silence_start:") {
            open = Some(s.max(0.0));
        } else if let Some(e) = num_after(line, "silence_end:") {
            if let Some(s) = open.take() {
                out.push((s, e.min(total_s)));
            }
        }
    }
    // Silencio hasta el final del tramo.
    if let Some(s) = open {
        out.push((s, total_s));
    }
    out
}

/// Instantes (segundos desde el inicio del tramo) en los que cambia el plano.
pub fn scene_changes(tools: &FfmpegTools, path: &Path, start_us: i64, dur_us: i64, threshold: f64, cancel: &CancelToken) -> Result<Vec<f64>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-nostdin"]);
    let [a, b, c, d] = window_args(start_us, dur_us);
    cmd.args([a, b]).arg("-i").arg(path).args([c, d]);
    // Se analiza a resolución reducida: mucho más rápido y con el mismo resultado.
    cmd.args(["-an", "-sn", "-dn", "-vf", &format!("scale=320:-2,select='gt(scene\\,{threshold})',showinfo"), "-f", "null", "-"]);
    let out = run(&mut cmd, cancel, timeout_for(dur_us))?;
    Ok(parse_scene_times(&String::from_utf8_lossy(&out.stderr)))
}

/// Nivel del ruido de fondo (dBFS RMS) de un tramo: el de las ventanas de
/// 100 ms más silenciosas (percentil 10, sin contar el silencio digital).
pub fn noise_floor(tools: &FfmpegTools, path: &Path, start_us: i64, dur_us: i64, cancel: &CancelToken) -> Result<Option<f64>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-nostdin"]);
    let [a, b, c, d] = window_args(start_us, dur_us);
    cmd.args([a, b]).arg("-i").arg(path).args([c, d]);
    cmd.args([
        "-vn",
        "-sn",
        "-dn",
        "-af",
        "aresample=48000,asetnsamples=n=4800:p=0,astats=metadata=1:reset=1:measure_perchannel=none,ametadata=print:key=lavfi.astats.Overall.RMS_level",
        "-f",
        "null",
        "-",
    ]);
    let out = run(&mut cmd, cancel, timeout_for(dur_us))?;
    Ok(parse_noise_floor(&String::from_utf8_lossy(&out.stderr)))
}

pub fn parse_noise_floor(stderr: &str) -> Option<f64> {
    let mut levels: Vec<f64> = stderr
        .lines()
        .filter_map(|l| l.split("lavfi.astats.Overall.RMS_level=").nth(1)?.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > -90.0)
        .collect();
    if levels.is_empty() {
        return None;
    }
    levels.sort_by(f64::total_cmp);
    Some(levels[(levels.len() - 1) / 10])
}

pub fn parse_scene_times(stderr: &str) -> Vec<f64> {
    stderr
        .lines()
        .filter(|l| l.contains("Parsed_showinfo"))
        .filter_map(|l| {
            let i = l.find("pts_time:")? + 9;
            l[i..].split_whitespace().next()?.parse::<f64>().ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_reports() {
        let ln = "[Parsed_loudnorm_0 @ 0x1] \n{\n\t\"input_i\" : \"-19.32\",\n\t\"input_tp\" : \"-1.10\"\n}";
        assert_eq!(parse_loudnorm(ln), Some(-19.32));
        assert_eq!(parse_loudnorm("\"input_i\" : \"-inf\","), None);
        let sd = "[silencedetect @ 0x] silence_start: 1.5\n[silencedetect @ 0x] silence_end: 2.75 | silence_duration: 1.25\n[silencedetect @ 0x] silence_start: 9.1\n";
        assert_eq!(parse_silences(sd, 10.0), vec![(1.5, 2.75), (9.1, 10.0)]);
        let sc = "[Parsed_showinfo_2 @ 0x] n:   0 pts:  45045 pts_time:1.5015  duration:1001\n[Parsed_showinfo_2 @ 0x] n:   1 pts: 90090 pts_time:3.003 duration";
        assert_eq!(parse_scene_times(sc), vec![1.5015, 3.003]);
        let nf: String = [-20.0, -35.5, -36.0, -34.0, -19.0, -21.0, -22.0, -23.0, -24.0, -25.0, -26.0]
            .iter()
            .map(|v| format!("[Parsed_ametadata_3 @ 0x] lavfi.astats.Overall.RMS_level={v}\n"))
            .collect::<String>()
            + "[Parsed_ametadata_3 @ 0x] lavfi.astats.Overall.RMS_level=-inf\n";
        assert_eq!(parse_noise_floor(&nf), Some(-35.5), "el percentil 10, sin el silencio digital");
        assert_eq!(parse_noise_floor("nada"), None);
    }
}

/// Frecuencia a la que se analiza el ritmo (de sobra para golpes de batería).
pub const BEAT_SAMPLE_RATE: u32 = 11_025;
const BEAT_HOP: usize = 128;
const BEAT_WIN: usize = 512;

/// Ritmo de un tramo de música: tempo (pulsos por minuto) e instantes de cada pulso
/// (segundos desde el inicio del tramo).
#[derive(Debug, Clone, PartialEq)]
pub struct BeatTrack {
    pub bpm: f64,
    pub beats: Vec<f64>,
}

/// Detecta el ritmo de un tramo de un medio (sonido mono a `BEAT_SAMPLE_RATE`).
pub fn beats(tools: &FfmpegTools, path: &Path, start_us: i64, dur_us: i64, cancel: &CancelToken) -> Result<Option<BeatTrack>> {
    let mut cmd = tools.ffmpeg_cmd();
    cmd.args(["-hide_banner", "-nostdin", "-v", "error"]);
    let [a, b, c, d] = window_args(start_us, dur_us);
    cmd.args([a, b]).arg("-i").arg(path).args([c, d]);
    cmd.args(["-vn", "-sn", "-dn", "-ac", "1", "-ar", &BEAT_SAMPLE_RATE.to_string(), "-f", "f32le", "-"]);
    let out = run(&mut cmd, cancel, timeout_for(dur_us))?;
    let samples: Vec<f32> = out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(beat_track(&samples, BEAT_SAMPLE_RATE as f64))
}

/// Fuerza de los ataques (cuánto sube la energía) cada `BEAT_HOP` muestras, sumada en
/// tres bandas (bombo, voces e instrumentos, platillos) para no depender de una sola.
pub fn onset_envelope(samples: &[f32], sample_rate: f64) -> Vec<f64> {
    use crate::timeline::style::{Biquad, BiquadKind};
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let bands: [&[Biquad]; 3] = [
        &[Biquad { kind: BiquadKind::Lowpass, freq: 150.0, q, gain: 0.0 }],
        &[Biquad { kind: BiquadKind::Highpass, freq: 150.0, q, gain: 0.0 }, Biquad { kind: BiquadKind::Lowpass, freq: 2500.0, q, gain: 0.0 }],
        &[Biquad { kind: BiquadKind::Highpass, freq: 2500.0, q, gain: 0.0 }],
    ];
    let frames = samples.len().saturating_sub(BEAT_WIN) / BEAT_HOP + 1;
    if samples.len() < BEAT_WIN {
        return Vec::new();
    }
    let mut env = vec![0.0; frames];
    for band in bands {
        // Señal filtrada (biquads en serie) y su energía en cada ventana.
        let mut x: Vec<f64> = samples.iter().map(|&v| v as f64).collect();
        for f in band {
            let [b0, b1, b2, a1, a2] = f.coefficients(sample_rate);
            let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
            for v in x.iter_mut() {
                let y = b0 * *v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
                (x2, x1, y2, y1) = (x1, *v, y1, y);
                *v = y;
            }
        }
        let mut prefix = vec![0.0; x.len() + 1];
        for (i, v) in x.iter().enumerate() {
            prefix[i + 1] = prefix[i] + v * v;
        }
        let log_e: Vec<f64> = (0..frames).map(|i| (1e-6 + (prefix[i * BEAT_HOP + BEAT_WIN] - prefix[i * BEAT_HOP]) / BEAT_WIN as f64).ln()).collect();
        for i in 1..frames {
            env[i] += (log_e[i] - log_e[i - 1]).max(0.0);
        }
    }
    // Se resta la media local (medio segundo) para quedarse con los golpes.
    let half = (0.25 * sample_rate / BEAT_HOP as f64) as usize;
    let mut prefix = vec![0.0; frames + 1];
    for (i, v) in env.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v;
    }
    (0..frames)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(frames));
            (env[i] - (prefix[b] - prefix[a]) / (b - a) as f64).max(0.0)
        })
        .collect()
}

/// Tempo y pulsos a partir de las muestras: el periodo sale de la autocorrelación de los
/// ataques (prefiriendo tempos cercanos a 120) y los pulsos, de una programación
/// dinámica que busca golpes fuertes separados por ese periodo (el método de Ellis).
pub fn beat_track(samples: &[f32], sample_rate: f64) -> Option<BeatTrack> {
    let env = onset_envelope(samples, sample_rate);
    let fps = sample_rate / BEAT_HOP as f64;
    let n = env.len();
    let (min_lag, max_lag) = ((fps * 60.0 / 200.0).floor() as usize, (fps * 60.0 / 60.0).ceil() as usize);
    if n < 2 * max_lag || env.iter().all(|&v| v <= 1e-9) {
        return None;
    }
    let ac = |lag: usize| -> f64 { (0..n - lag).map(|i| env[i] * env[i + lag]).sum::<f64>() / (n - lag) as f64 };
    let acs: Vec<f64> = (0..=max_lag + 1).map(|l| if l >= min_lag.saturating_sub(1) { ac(l) } else { 0.0 }).collect();
    let weight = |lag: f64| {
        let bpm = 60.0 * fps / lag;
        (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp()
    };
    let best = (min_lag..=max_lag).max_by(|&a, &b| (acs[a] * weight(a as f64)).total_cmp(&(acs[b] * weight(b as f64))))?;
    if acs[best] <= 0.0 {
        return None;
    }
    // Periodo con decimales (parábola por los tres valores alrededor del máximo).
    let (y0, y1, y2) = (acs[best - 1], acs[best], acs[best + 1]);
    let den = y0 - 2.0 * y1 + y2;
    let period = best as f64 + if den.abs() > 1e-12 { (0.5 * (y0 - y2) / den).clamp(-0.5, 0.5) } else { 0.0 };
    // Programación dinámica: cada pulso viene del mejor anterior a una distancia parecida al periodo.
    let tight = 100.0;
    let mut score = vec![0.0f64; n];
    let mut back = vec![usize::MAX; n];
    for t in 0..n {
        let (lo, hi) = ((t as f64 - 2.0 * period).max(0.0) as usize, (t as f64 - period / 2.0).floor());
        let mut best_prev = (0.0, usize::MAX);
        if hi >= 0.0 {
            let last = (hi as usize).min(t.saturating_sub(1));
            for (p, prev) in score.iter().enumerate().take(last + 1).skip(lo) {
                let gap = (t - p) as f64 / period;
                let s = prev - tight * gap.ln().powi(2);
                if best_prev.1 == usize::MAX || s > best_prev.0 {
                    best_prev = (s, p);
                }
            }
        }
        score[t] = env[t] + best_prev.0.max(0.0);
        if best_prev.0 > 0.0 {
            back[t] = best_prev.1;
        }
    }
    // El último pulso: el de mejor puntuación en el último periodo.
    let tail = (n as f64 - period).max(0.0) as usize;
    let mut t = (tail..n).max_by(|&a, &b| score[a].total_cmp(&score[b]))?;
    let mut idx = vec![t];
    while back[t] != usize::MAX {
        t = back[t];
        idx.push(t);
    }
    idx.reverse();
    // Instante del ataque: el cambio entre una ventana y la siguiente cae al final de la
    // primera, a medio salto del comienzo de la ventana nueva.
    let offset = (BEAT_WIN - BEAT_HOP / 2) as f64 / sample_rate;
    let beats = idx.iter().map(|&i| i as f64 / fps + offset - BEAT_HOP as f64 / sample_rate).filter(|&s| s >= 0.0).collect();
    Some(BeatTrack { bpm: 60.0 * fps / period, beats })
}

#[cfg(test)]
mod beat_tests {
    use super::*;

    /// Golpes secos (un clic con un poco de ruido de fondo) cada `60 / bpm` segundos.
    fn clicks(bpm: f64, secs: f64, first: f64) -> Vec<f32> {
        let sr = BEAT_SAMPLE_RATE as f64;
        let mut s: Vec<f32> = (0..(secs * sr) as usize).map(|i| 0.01 * ((i as f32 * 12.9898).sin() * 43758.545).fract()).collect();
        let mut t = first;
        while t < secs {
            let i0 = (t * sr) as usize;
            for k in 0..400.min(s.len().saturating_sub(i0)) {
                s[i0 + k] += 0.8 * (-(k as f32) / 60.0).exp() * (k as f32 * 0.9).sin();
            }
            t += 60.0 / bpm;
        }
        s
    }

    #[test]
    fn finds_the_tempo_and_the_beats() {
        for (bpm, first) in [(120.0, 0.25), (95.0, 0.1), (140.0, 0.4)] {
            let track = beat_track(&clicks(bpm, 12.0, first), BEAT_SAMPLE_RATE as f64).expect("ritmo");
            assert!((track.bpm - bpm).abs() / bpm < 0.03, "{bpm}: {}", track.bpm);
            let period = 60.0 / bpm;
            // Cada pulso cae sobre un golpe (a menos de 20 ms) y no falta casi ninguno.
            for b in &track.beats {
                let k = ((b - first) / period).round();
                assert!((b - (first + k * period)).abs() < 0.02, "{bpm}: pulso en {b:.3}");
            }
            let expected = ((12.0 - first) / period).floor() as usize + 1;
            assert!(track.beats.len() + 2 >= expected, "{bpm}: {} de {expected}", track.beats.len());
        }
    }

    #[test]
    fn silence_has_no_rhythm() {
        assert!(beat_track(&vec![0.0; 11_025 * 5], BEAT_SAMPLE_RATE as f64).is_none());
        assert!(beat_track(&[0.1; 100], BEAT_SAMPLE_RATE as f64).is_none());
    }
}
