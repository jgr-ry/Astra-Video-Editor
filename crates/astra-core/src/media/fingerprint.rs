//! Huella rápida de un archivo para reconocerlo aunque cambie de ruta.
//!
//! Leer archivos de vídeo de varios gigas completos sería lento, así que la
//! huella combina el tamaño con un hash XXH3-128 del primer y el último MiB.
//! Es suficiente para detectar duplicados y reubicar medios, no para seguridad.

use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use xxhash_rust::xxh3::Xxh3;

const SAMPLE: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fingerprint {
    pub size: u64,
    /// Hash hexadecimal de 32 caracteres.
    pub hash: String,
}

impl Fingerprint {
    pub fn compute(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut hasher = Xxh3::new();
        hasher.update(&size.to_le_bytes());

        let mut buf = vec![0u8; SAMPLE as usize];
        let head = read_up_to(&mut file, &mut buf)?;
        hasher.update(&buf[..head]);

        if size > SAMPLE * 2 {
            file.seek(SeekFrom::Start(size - SAMPLE))?;
            let tail = read_up_to(&mut file, &mut buf)?;
            hasher.update(&buf[..tail]);
        } else if size > SAMPLE {
            let tail = read_up_to(&mut file, &mut buf)?;
            hasher.update(&buf[..tail]);
        }

        Ok(Self {
            size,
            hash: format!("{:032x}", hasher.digest128()),
        })
    }

    /// Clave corta para nombrar los archivos derivados en la caché.
    pub fn cache_key(&self) -> &str {
        &self.hash
    }
}

fn read_up_to(file: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn same_content_same_fingerprint_different_content_differs() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.bin");
        let b = dir.path().join("b.bin");
        let c = dir.path().join("c.bin");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        File::create(&a).unwrap().write_all(&data).unwrap();
        File::create(&b).unwrap().write_all(&data).unwrap();
        let mut changed = data.clone();
        *changed.last_mut().unwrap() ^= 0xFF;
        File::create(&c).unwrap().write_all(&changed).unwrap();

        let fa = Fingerprint::compute(&a).unwrap();
        assert_eq!(fa, Fingerprint::compute(&b).unwrap());
        assert_ne!(fa, Fingerprint::compute(&c).unwrap());
        assert_eq!(fa.size, 3_000_000);
        assert_eq!(fa.hash.len(), 32);
    }
}
