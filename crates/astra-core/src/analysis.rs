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
