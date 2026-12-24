//! Reading an offered signature image: its type, size and natural dimensions, and the `data:`
//! URL the value keeps (RC-SIGNATURE-PAD-4).

use super::path::ImageSignature;
use crate::common::part::slice_part;
use crate::{format_bytes, strings};

/// The image types a signature accepts.
const ACCEPTED: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/gif"];

/// The largest signature image by default: 2 MB.
pub const DEFAULT_MAX_IMAGE_SIZE: u64 = 2 * 1024 * 1024;

/// Why an offered image was refused, as the image area says it.
pub(crate) fn read_image(bytes: &[u8], mime: &str, max: u64) -> Result<ImageSignature, String> {
    // The content decides, as when a browser decodes it: systems name a file's type by its
    // extension, which may be wrong or unusual (`image/jpg`).
    let mime = sniff(bytes).map_or_else(|| mime.to_lowercase(), str::to_owned);
    if !ACCEPTED.contains(&mime.as_str()) {
        return Err(strings::SIGNATURE_IMAGE_TYPE.to_owned());
    }
    if bytes.len() as u64 > max {
        return Err(strings::signature_image_size(&format_bytes(max)));
    }
    let (width, height) = dimensions(bytes, &mime)
        .filter(|(width, height)| *width > 0 && *height > 0)
        .ok_or_else(|| strings::SIGNATURE_IMAGE_UNREADABLE.to_owned())?;
    Ok(ImageSignature {
        src: format!("data:{mime};base64,{}", encode_base64(bytes)),
        mime,
        width,
        height,
    })
}

/// The type the leading bytes show.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() >= 12
        && slice_part(bytes, ..4) == b"RIFF"
        && slice_part(bytes, 8..12) == b"WEBP"
    {
        Some("image/webp")
    } else {
        None
    }
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
    ])))
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
    ])))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        0,
    ]))
}

/// The natural size an image's header gives, when the bytes are the type they claim.
pub(crate) fn dimensions(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
    match (mime, sniff(bytes)?) {
        ("image/png", "image/png") => {
            let word = |at: usize| -> Option<u32> {
                Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
            };
            Some((word(16)?, word(20)?))
        }
        ("image/gif", "image/gif") => Some((le16(bytes, 6)?, le16(bytes, 8)?)),
        ("image/webp", "image/webp") => match bytes.get(12..16)? {
            b"VP8 " => Some((le16(bytes, 26)? & 0x3FFF, le16(bytes, 28)? & 0x3FFF)),
            b"VP8L" => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
            }
            b"VP8X" => Some((le24(bytes, 24)? + 1, le24(bytes, 27)? + 1)),
            _ => None,
        },
        ("image/jpeg", "image/jpeg") => {
            let mut at = 2;
            while at + 9 < bytes.len() {
                let &[0xFF, marker] = bytes.get(at..at + 2)? else {
                    return None;
                };
                let length = be16(bytes, at + 2)? as usize;
                // A start-of-frame segment holds the height, then the width.
                if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                    return Some((be16(bytes, at + 7)?, be16(bytes, at + 5)?));
                }
                at += 2 + length;
            }
            None
        }
        _ => None,
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(*chunk.first().unwrap_or(&0)) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                let six = (triple >> (18 - 6 * index)) & 0x3F;
                out.push(char::from(
                    ALPHABET.get(six as usize).copied().unwrap_or(b'='),
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

const INVALID: u8 = 0xFF;

/// Each byte's value in [`ALPHABET`], or [`INVALID`].
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated at compile time, where an index out of range fails the build"
)]
const DECODE: [u8; 256] = {
    let mut table = [INVALID; 256];
    let mut six = 0u8;
    while (six as usize) < ALPHABET.len() {
        table[ALPHABET[six as usize] as usize] = six;
        six += 1;
    }
    table
};

/// The bytes of a base64 `data:` URL, to show the image.
pub(crate) fn data_url_bytes(src: &str) -> Option<Vec<u8>> {
    let (_, data) = src.strip_prefix("data:")?.split_once(";base64,")?;
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in data.bytes().filter(|byte| *byte != b'=') {
        let six = DECODE.get(usize::from(byte)).copied().unwrap_or(INVALID);
        if six == INVALID {
            return None;
        }
        buffer = (buffer << 6) | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((buffer >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        bytes
    }

    #[test]
    fn reads_a_png_into_a_data_url() {
        let image = read_image(&png(320, 90), "image/png", DEFAULT_MAX_IMAGE_SIZE).unwrap();
        assert_eq!((image.width, image.height), (320, 90));
        assert!(image.src.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(data_url_bytes(&image.src), Some(png(320, 90)));
    }

    #[test]
    fn refuses_other_types_large_and_unreadable_images() {
        assert_eq!(
            read_image(b"%PDF", "application/pdf", 10),
            Err(strings::SIGNATURE_IMAGE_TYPE.to_owned())
        );
        assert_eq!(
            read_image(&png(1, 1), "image/png", 4),
            Err("Choose an image of 4 B or less.".to_owned())
        );
        assert_eq!(
            read_image(b"not a png", "image/png", 100),
            Err(strings::SIGNATURE_IMAGE_UNREADABLE.to_owned())
        );
    }

    #[test]
    fn decodes_what_it_encodes_and_refuses_other_letters() {
        let bytes: Vec<u8> = (0..=255).collect();
        let src = format!("data:image/png;base64,{}", encode_base64(&bytes));
        assert_eq!(data_url_bytes(&src), Some(bytes));
        assert_eq!(data_url_bytes("data:image/png;base64,ab$d"), None);
        assert_eq!(data_url_bytes("image/png;base64,abcd"), None);
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(encode_base64(b"Ma"), "TWE=");
        assert_eq!(encode_base64(b"Man"), "TWFu");
        assert_eq!(data_url_bytes("data:x;base64,TWE="), Some(b"Ma".to_vec()));
    }
}
