//! What a file is, from its first bytes. The name and what the browser says do not count.

use super::dto::MediaKind;

/// Enough for every check here.
pub const HEAD: u64 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub kind: MediaKind,
    pub content_type: &'static str,
    pub extension: &'static str,
}

const fn format(kind: MediaKind, content_type: &'static str, extension: &'static str) -> Format {
    Format {
        kind,
        content_type,
        extension,
    }
}

pub const JPEG: Format = format(MediaKind::Image, "image/jpeg", "jpg");
pub const PNG: Format = format(MediaKind::Image, "image/png", "png");
pub const WEBP: Format = format(MediaKind::Image, "image/webp", "webp");
pub const GIF: Format = format(MediaKind::Image, "image/gif", "gif");
const MP4: Format = format(MediaKind::Video, "video/mp4", "mp4");
const WEBM: Format = format(MediaKind::Video, "video/webm", "webm");
const M4A: Format = format(MediaKind::Audio, "audio/mp4", "m4a");
const MP3: Format = format(MediaKind::Audio, "audio/mpeg", "mp3");
const OGG: Format = format(MediaKind::Audio, "audio/ogg", "ogg");
const WAV: Format = format(MediaKind::Audio, "audio/wav", "wav");
const PDF: Format = format(MediaKind::File, "application/pdf", "pdf");
const ZIP: Format = format(MediaKind::File, "application/zip", "zip");

/// SVG and HTML have no place here: both can hold scripts.
pub fn read(head: &[u8]) -> Option<Format> {
    let at = |from: usize, what: &[u8]| head.get(from..from + what.len()) == Some(what);
    let brand = head.get(8..12).filter(|_| at(4, b"ftyp"));
    Some(match brand {
        Some(b"M4A " | b"M4B ") => M4A,
        Some(
            b"isom" | b"iso2" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"M4V "
            | b"dash",
        ) => MP4,
        Some(_) => return None,
        None if at(0, b"\xFF\xD8\xFF") => JPEG,
        None if at(0, b"\x89PNG\r\n\x1A\n") => PNG,
        None if at(0, b"GIF87a") || at(0, b"GIF89a") => GIF,
        None if at(0, b"RIFF") && at(8, b"WEBP") => WEBP,
        None if at(0, b"RIFF") && at(8, b"WAVE") => WAV,
        None if at(0, b"\x1A\x45\xDF\xA3") && head.windows(4).any(|part| part == b"webm") => WEBM,
        None if at(0, b"OggS") => OGG,
        None if at(0, b"ID3") || at(0, b"\xFF\xFB") || at(0, b"\xFF\xF3") => MP3,
        None if at(0, b"%PDF-") => PDF,
        None if at(0, b"PK\x03\x04") => ZIP,
        None => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_decide() {
        for (head, format) in [
            (&b"\xFF\xD8\xFF\xE0....JFIF"[..], JPEG),
            (b"\x89PNG\r\n\x1A\n....IHDR", PNG),
            (b"RIFF....WEBPVP8 ", WEBP),
            (b"....ftypisom....", MP4),
            (b"....ftypM4A ....", M4A),
            (b"\x1A\x45\xDF\xA3........webm", WEBM),
            (b"%PDF-1.7", PDF),
            (b"PK\x03\x04....", ZIP),
        ] {
            assert_eq!(read(head), Some(format));
        }
        for head in [
            &b""[..],
            b"<svg xmlns=",
            b"<!DOCTYPE html>",
            b"MZ......",
            b"....ftypavif",
            b"....ftypheic",
            b"\x1A\x45\xDF\xA3....matroska",
        ] {
            assert_eq!(read(head), None);
        }
    }
}
