//! Imágenes adjuntas a una conversación con un agente (asistente y chat de «Trabajar»).
//!
//! Llegan desde la interfaz en base64 con su tipo. Se validan aquí (tipo, número y
//! tamaño) antes de enviarlas: a Claude Code como bloque `image` del mensaje y a Codex
//! como archivo con `-i`.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Máximo de imágenes por mensaje.
pub const MAX_IMAGES: usize = 4;
/// Tamaño máximo de cada imagen ya decodificada.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

/// Imagen en base64 con su tipo MIME (`image/png`, `image/jpeg`, `image/gif`, `image/webp`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    /// Tipo MIME.
    pub media_type: String,
    /// Contenido en base64 (sin el prefijo `data:`).
    pub data: String,
}

impl Image {
    /// Extensión de archivo para el tipo.
    fn extension(&self) -> &'static str {
        match self.media_type.as_str() {
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => "png",
        }
    }

    /// Bloque `image` de un mensaje de Claude Code.
    pub fn claude_block(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "image",
            "source": { "type": "base64", "media_type": self.media_type, "data": self.data },
        })
    }
}

/// Comprueba tipo, número y tamaño.
///
/// # Errors
/// Se niega con tipos no admitidos, demasiadas imágenes o imágenes demasiado grandes.
pub fn validate(images: &[Image]) -> Result<()> {
    if images.len() > MAX_IMAGES {
        return Err(Error::Refused(tr!(
            "como máximo {MAX_IMAGES} imágenes por mensaje",
            "at most {MAX_IMAGES} images per message"
        )));
    }
    for image in images {
        if !matches!(
            image.media_type.as_str(),
            "image/png" | "image/jpeg" | "image/gif" | "image/webp"
        ) {
            return Err(Error::Refused(tr!(
                "tipo de imagen no admitido: {}",
                "image type not supported: {}",
                image.media_type
            )));
        }
        if image.data.len() / 4 * 3 > MAX_BYTES {
            return Err(Error::Refused(
                pick("una imagen supera los 5 MB", "an image is larger than 5 MB").into(),
            ));
        }
        decode_base64(&image.data)?;
    }
    Ok(())
}

/// Lee una imagen de disco (por ejemplo, elegida con el diálogo de archivos).
///
/// # Errors
/// Se niega si la extensión no es de imagen o el archivo es demasiado grande.
pub fn from_path(path: &Path) -> Result<Image> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let media_type = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => {
            return Err(Error::Refused(tr!(
                "{} no es una imagen admitida",
                "{} is not a supported image",
                path.display()
            )));
        }
    };
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Refused(
            pick("la imagen supera los 5 MB", "the image is larger than 5 MB").into(),
        ));
    }
    Ok(Image {
        media_type: media_type.into(),
        data: encode_base64(&bytes),
    })
}

/// Escribe las imágenes en `dir` y devuelve sus rutas (para `codex -i`).
///
/// # Errors
/// Devuelve error si alguna no se puede decodificar o escribir.
pub fn write_all(images: &[Image], dir: &Path) -> Result<Vec<PathBuf>> {
    images
        .iter()
        .enumerate()
        .map(|(i, image)| {
            let path = dir.join(format!("imagen-{}.{}", i + 1, image.extension()));
            std::fs::write(&path, decode_base64(&image.data)?).map_err(|e| Error::io(&path, e))?;
            Ok(path)
        })
        .collect()
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Codifica en base64 estándar con relleno.
pub fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodifica base64 estándar (admite saltos de línea y relleno).
///
/// # Errors
/// Se niega si hay caracteres fuera del alfabeto.
pub fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => {
                return Err(Error::Refused(
                    pick("imagen con base64 no válido", "image with invalid base64").into(),
                ));
            }
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip_and_validation() {
        for sample in [&b""[..], b"a", b"ab", b"abc", b"hola mundo\x00\xff"] {
            assert_eq!(decode_base64(&encode_base64(sample)).unwrap(), sample);
        }
        assert_eq!(encode_base64(b"Man"), "TWFu");
        assert!(decode_base64("@@").is_err());
        let ok = Image {
            media_type: "image/png".into(),
            data: encode_base64(b"png"),
        };
        assert!(validate(std::slice::from_ref(&ok)).is_ok());
        let bad = Image {
            media_type: "text/html".into(),
            data: ok.data.clone(),
        };
        assert!(validate(&[bad]).is_err());
        assert!(validate(&vec![ok; MAX_IMAGES + 1]).is_err());
    }

    fn image(media_type: &str, bytes: &[u8]) -> Image {
        Image {
            media_type: media_type.into(),
            data: encode_base64(bytes),
        }
    }

    #[test]
    fn decodes_full_alphabet_and_ignores_whitespace() {
        // Bytes que en base64 usan `+` y `/`, con saltos de línea y espacios intercalados.
        let bytes = [0xfb, 0xff, 0xbf];
        assert_eq!(encode_base64(&bytes), "+/+/");
        assert_eq!(decode_base64("+/\r\n+ /").unwrap(), bytes);
        let err = decode_base64("TWF*").unwrap_err();
        assert!(err.to_string().contains("base64 no válido"), "{err}");
    }

    #[test]
    fn validate_rejects_oversized_and_corrupt_images() {
        // Base64 de más de 5 MB decodificados: se rechaza sin decodificarlo.
        let big = Image {
            media_type: "image/jpeg".into(),
            data: "A".repeat(MAX_BYTES / 3 * 4 + 8),
        };
        let err = validate(&[big]).unwrap_err();
        assert!(err.to_string().contains("supera los 5 MB"), "{err}");
        let corrupt = Image {
            media_type: "image/gif".into(),
            data: "no es base64!".into(),
        };
        assert!(validate(&[corrupt]).is_err());
        let err = validate(&[image("image/svg+xml", b"<svg/>")]).unwrap_err();
        assert!(err.to_string().contains("image/svg+xml"), "{err}");
    }

    #[test]
    fn claude_block_wraps_base64_source() {
        let png = image("image/png", b"png");
        assert_eq!(
            png.claude_block(),
            serde_json::json!({
                "type": "image",
                "source": { "type": "base64", "media_type": "image/png", "data": png.data },
            })
        );
    }

    #[test]
    fn reads_images_from_disk_by_extension() {
        let dir = tempfile::tempdir().unwrap();
        for (name, media_type) in [
            ("a.png", "image/png"),
            ("b.JPG", "image/jpeg"),
            ("c.jpeg", "image/jpeg"),
            ("d.gif", "image/gif"),
            ("e.webp", "image/webp"),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, name.as_bytes()).unwrap();
            let read = from_path(&path).unwrap();
            assert_eq!(read.media_type, media_type);
            assert_eq!(decode_base64(&read.data).unwrap(), name.as_bytes());
        }
        let text = dir.path().join("notas.txt");
        std::fs::write(&text, "hola").unwrap();
        let err = from_path(&text).unwrap_err();
        assert!(
            err.to_string().contains("no es una imagen admitida"),
            "{err}"
        );
        assert!(from_path(&dir.path().join("sin-extension")).is_err());
        // Extensión válida pero el archivo no existe: error de lectura con la ruta.
        let missing = dir.path().join("falta.png");
        let err = from_path(&missing).unwrap_err();
        assert!(err.to_string().contains("falta.png"), "{err}");
        let big = dir.path().join("grande.png");
        std::fs::write(&big, vec![0u8; MAX_BYTES + 1]).unwrap();
        let err = from_path(&big).unwrap_err();
        assert!(err.to_string().contains("supera los 5 MB"), "{err}");
    }

    #[test]
    fn writes_images_with_extension_by_type() {
        let dir = tempfile::tempdir().unwrap();
        let images = [
            image("image/png", b"uno"),
            image("image/jpeg", b"dos"),
            image("image/gif", b"tres"),
            image("image/webp", b"cuatro"),
        ];
        let files = write_all(&images, dir.path()).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "imagen-1.png",
                "imagen-2.jpg",
                "imagen-3.gif",
                "imagen-4.webp"
            ]
        );
        assert_eq!(std::fs::read(&files[3]).unwrap(), b"cuatro");
        // Una imagen que no se puede decodificar no deja continuar.
        let bad = Image {
            media_type: "image/png".into(),
            data: "%%".into(),
        };
        assert!(write_all(&[bad], dir.path()).is_err());
        // Carpeta inexistente: error de escritura con la ruta.
        let err = write_all(&images[..1], &dir.path().join("no-existe")).unwrap_err();
        assert!(err.to_string().contains("imagen-1.png"), "{err}");
    }
}
