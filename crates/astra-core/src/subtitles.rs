//! Subtítulos SRT (y WebVTT al importar).
//!
//! Al importar, cada subtítulo se convierte en un clip de texto en una pista
//! propia; al exportar, los clips de texto de una pista se escriben como SRT.

use crate::{AstraError, Result};

/// Un subtítulo: tiempos en milisegundos y texto (con saltos de línea).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

fn parse_time(s: &str) -> Option<i64> {
    // 00:00:01,500 · 00:01.500 · 1:02:03.004
    let s = s.trim().replace(',', ".");
    let (hms, frac) = s.split_once('.').unwrap_or((&s, "0"));
    let parts: Vec<&str> = hms.split(':').collect();
    let nums: Option<Vec<i64>> = parts.iter().map(|p| p.trim().parse::<i64>().ok()).collect();
    let nums = nums?;
    let (h, m, sec) = match nums.as_slice() {
        [h, m, s] => (*h, *m, *s),
        [m, s] => (0, *m, *s),
        _ => return None,
    };
    let frac: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
    let ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse::<i64>().ok()?,
    };
    // Más de mil horas no es un subtítulo real (y evita desbordar los cálculos).
    if m >= 60 || sec >= 60 || !(0..1000).contains(&h) || m < 0 || sec < 0 {
        return None;
    }
    Some(((h * 60 + m) * 60 + sec) * 1000 + ms)
}

#[cfg(test)]
mod overflow_tests {
    #[test]
    fn absurd_timestamps_are_rejected_without_panicking() {
        let srt = "1\n9999999999999:00:00,000 --> 9999999999999:00:01,000\nhola\n\n2\n00:00:01,000 --> 00:00:02,000\nbien\n";
        let cues = super::parse(srt).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "bien");
    }
}

/// Quita etiquetas de formato sencillas (`<i>`, `<b>`, `<font …>`, `{\an8}`).
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_angle = false;
    let mut depth_brace = false;
    for c in s.chars() {
        match c {
            '<' => depth_angle = true,
            '>' if depth_angle => depth_angle = false,
            '{' => depth_brace = true,
            '}' if depth_brace => depth_brace = false,
            _ if depth_angle || depth_brace => {}
            _ => out.push(c),
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ")
}

/// Lee subtítulos SRT o WebVTT. Tolera BOM, CRLF, numeración ausente y líneas en blanco extra.
pub fn parse(content: &str) -> Result<Vec<Cue>> {
    let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in content.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(pos) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let (a, b) = lines[pos].split_once("-->").expect("contiene -->");
        // En WebVTT pueden seguir ajustes de posición tras el tiempo final.
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_time(a), parse_time(b)) else { continue };
        if end <= start {
            continue;
        }
        let text = lines[pos + 1..].iter().map(|l| strip_tags(l).trim().to_string()).collect::<Vec<_>>().join("\n");
        if text.trim().is_empty() {
            continue;
        }
        cues.push(Cue { start_ms: start, end_ms: end, text });
    }
    if cues.is_empty() {
        return Err(AstraError::InvalidInput("El archivo no contiene subtítulos reconocibles (SRT o WebVTT).".into()));
    }
    cues.sort_by_key(|c| c.start_ms);
    Ok(cues)
}

fn fmt_time(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000)
}

/// Escribe subtítulos en formato SRT (UTF-8, saltos de línea de Windows).
pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!("{}\r\n{} --> {}\r\n{}\r\n\r\n", i + 1, fmt_time(c.start_ms), fmt_time(c.end_ms), c.text.replace('\n', "\r\n")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_with_quirks() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\nHola <i>mundo</i>\r\nSegunda línea\r\n\r\n\r\n2\r\n00:00:04,250 --> 00:00:05,000\r\n{\\an8}Arriba &amp; abajo\r\n";
        let cues = parse(srt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], Cue { start_ms: 1000, end_ms: 3500, text: "Hola mundo\nSegunda línea".into() });
        assert_eq!(cues[1].text, "Arriba & abajo");
        assert_eq!(cues[1].start_ms, 4250);
    }

    #[test]
    fn parses_webvtt_and_round_trips_srt() {
        let vtt = "WEBVTT\n\n00:01.200 --> 00:02.000 align:start\nCorto\n\n01:00:00.000 --> 01:00:01.500\nLargo";
        let cues = parse(vtt).unwrap();
        assert_eq!(cues[0].start_ms, 1200);
        assert_eq!(cues[1].start_ms, 3_600_000);
        let srt = to_srt(&cues);
        assert!(srt.starts_with("1\r\n00:00:01,200 --> 00:00:02,000\r\nCorto"));
        assert_eq!(parse(&srt).unwrap(), cues);
        assert!(parse("nada útil").is_err());
    }
}
