//! Reads a picture and writes a new one from its pixels. Location, camera, comments and anything hidden
//! behind the picture stay behind.

use std::io::Cursor;

use image::{
    AnimationDecoder, DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader,
    Limits,
    codecs::{
        gif::{GifDecoder, GifEncoder, Repeat},
        jpeg::JpegEncoder,
        png::PngEncoder,
        webp::WebPEncoder,
    },
    imageops::FilterType,
    metadata::Orientation,
};

use super::signature::{Format, GIF, JPEG, PNG, WEBP};

/// 50 million pixels, such as 8660 x 5773. All frames of an animation together may have twice that.
const MOST_PIXELS: u64 = 50_000_000;
const LONGEST_SIDE: u32 = 16_000;
/// A colour profile larger than this belongs to a printing press.
const LARGEST_PROFILE: usize = 64 * 1024;
const WIDTHS: [u32; 4] = [320, 640, 1280, 1920];
const QUALITY: u8 = 85;

pub struct Picture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
    /// Smaller copies, by width.
    pub sizes: Vec<(u32, Vec<u8>)>,
}

type Problem = &'static str;
const BROKEN: Problem = "broken_picture";
const TOO_MANY_PIXELS: Problem = "too_many_pixels";

fn fits(width: u32, height: u32) -> Result<(), Problem> {
    let pixels = u64::from(width) * u64::from(height);
    let fits = pixels <= MOST_PIXELS && width.max(height) <= LONGEST_SIDE;
    fits.then_some(()).ok_or(TOO_MANY_PIXELS)
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits.max_alloc = Some(512 * 1024 * 1024);
    limits
}

/// Takes seconds of processor time, so it never runs on a thread that answers requests.
pub fn write_again(format: Format, bytes: &[u8]) -> Result<Picture, Problem> {
    if format == GIF {
        return animation(bytes);
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| BROKEN)?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|_| BROKEN)?;
    let (width, height) = decoder.dimensions();
    fits(width, height)?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let profile = profile.filter(|profile| profile.len() <= LARGEST_PROFILE);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| BROKEN)?;
    picture.apply_orientation(turned);

    // WebP can only be written without loss here, which is far larger for photos.
    let format = match format {
        WEBP if !picture.color().has_alpha() => JPEG,
        format => format,
    };
    let mut sizes = Vec::new();
    for width in WIDTHS.into_iter().filter(|width| *width < picture.width()) {
        let height = u64::from(picture.height()) * u64::from(width) / u64::from(picture.width());
        let height = u32::try_from(height).unwrap_or(1).max(1);
        let small = picture.resize_exact(width, height, FilterType::CatmullRom);
        sizes.push((width, encode(format, &small, profile.as_deref())?));
    }
    Ok(Picture {
        format,
        width: picture.width(),
        height: picture.height(),
        bytes: encode(format, &picture, profile.as_deref())?,
        sizes,
    })
}

fn encode(
    format: Format,
    picture: &DynamicImage,
    profile: Option<&[u8]>,
) -> Result<Vec<u8>, Problem> {
    fn write(
        mut encoder: impl ImageEncoder,
        profile: Option<&[u8]>,
        pixels: &[u8],
        picture: &DynamicImage,
        color: ExtendedColorType,
    ) -> Result<(), Problem> {
        if let Some(profile) = profile {
            // Without a profile the colours are slightly off, which is better than no picture.
            let _ = encoder.set_icc_profile(profile.to_vec());
        }
        encoder
            .write_image(pixels, picture.width(), picture.height(), color)
            .map_err(|_| BROKEN)
    }

    let mut done = Vec::new();
    match format {
        JPEG => {
            let pixels = picture.to_rgb8();
            let encoder = JpegEncoder::new_with_quality(&mut done, QUALITY);
            write(encoder, profile, &pixels, picture, ExtendedColorType::Rgb8)?;
        }
        PNG | WEBP => {
            let (pixels, color) = if picture.color().has_alpha() {
                (picture.to_rgba8().into_raw(), ExtendedColorType::Rgba8)
            } else {
                (picture.to_rgb8().into_raw(), ExtendedColorType::Rgb8)
            };
            if format == PNG {
                write(PngEncoder::new(&mut done), profile, &pixels, picture, color)?;
            } else {
                let encoder = WebPEncoder::new_lossless(&mut done);
                write(encoder, profile, &pixels, picture, color)?;
            }
        }
        _ => return Err(BROKEN),
    }
    Ok(done)
}

/// A GIF keeps its movement and gets no smaller copies.
fn animation(bytes: &[u8]) -> Result<Picture, Problem> {
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|_| BROKEN)?;
    decoder.set_limits(limits()).map_err(|_| BROKEN)?;
    let (width, height) = decoder.dimensions();
    fits(width, height)?;
    let each = u64::from(width) * u64::from(height);
    let most = (2 * MOST_PIXELS / each.max(1)).max(1);
    let mut done = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut done, 10);
        encoder.set_repeat(Repeat::Infinite).map_err(|_| BROKEN)?;
        let mut count = 0;
        for frame in decoder.into_frames() {
            count += 1;
            if count > most {
                return Err(TOO_MANY_PIXELS);
            }
            encoder
                .encode_frame(frame.map_err(|_| BROKEN)?)
                .map_err(|_| BROKEN)?;
        }
        if count == 0 {
            return Err(BROKEN);
        }
    }
    Ok(Picture {
        format: GIF,
        width,
        height,
        bytes: done,
        sizes: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    fn photo(width: u32, height: u32) -> DynamicImage {
        RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        })
        .into()
    }

    #[test]
    fn a_photo_is_written_again_without_what_was_hidden_in_it() {
        let mut bytes = encode(JPEG, &photo(1000, 500), None).unwrap();
        // A comment right after the start, and a page after the end.
        let comment = b"\xFF\xFE\x00\x12<script>secret";
        bytes.splice(2..2, comment.iter().copied().chain(*b"  "));
        bytes.extend_from_slice(b"<html><script>alert(1)</script>");
        let done = write_again(JPEG, &bytes).unwrap();
        assert_eq!((done.width, done.height), (1000, 500));
        let widths: Vec<_> = done.sizes.iter().map(|(width, _)| *width).collect();
        assert_eq!(widths, [320, 640]);
        for file in done.sizes.iter().map(|(_, file)| file).chain([&done.bytes]) {
            assert!(!file.windows(7).any(|part| part == b"<script"));
        }
        let small = image::load_from_memory(&done.sizes[0].1).unwrap();
        assert_eq!((small.width(), small.height()), (320, 160));
    }

    #[test]
    fn a_turned_photo_stands_upright() {
        // Orientation 6: the camera was turned to the right.
        let exif = b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut bytes = encode(JPEG, &photo(40, 20), None).unwrap();
        let mut part = vec![0xFF, 0xE1, 0, (exif.len() + 2) as u8];
        part.extend_from_slice(exif);
        bytes.splice(2..2, part);
        let done = write_again(JPEG, &bytes).unwrap();
        assert_eq!((done.width, done.height), (20, 40));
        assert!(!done.bytes.windows(4).any(|part| part == b"Exif"));
    }

    #[test]
    fn transparency_and_movement_stay() {
        let glass = DynamicImage::from(RgbaImage::from_pixel(9, 9, Rgba([1, 2, 3, 100])));
        for format in [PNG, WEBP] {
            let done = write_again(format, &encode(format, &glass, None).unwrap()).unwrap();
            assert_eq!(done.format, format);
            assert!(
                image::load_from_memory(&done.bytes)
                    .unwrap()
                    .color()
                    .has_alpha()
            );
        }
        let opaque = write_again(WEBP, &encode(WEBP, &photo(9, 9), None).unwrap()).unwrap();
        assert_eq!(opaque.format, JPEG);

        let mut moving = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut moving);
            for shade in [0, 90, 200] {
                let frame = RgbaImage::from_pixel(8, 8, Rgba([shade, shade, shade, 255]));
                encoder.encode_frame(image::Frame::new(frame)).unwrap();
            }
        }
        let done = write_again(GIF, &moving).unwrap();
        let frames = GifDecoder::new(Cursor::new(&done.bytes))
            .unwrap()
            .into_frames();
        assert_eq!(frames.count(), 3);
    }

    #[test]
    fn broken_and_enormous_pictures_are_refused() {
        assert_eq!(write_again(JPEG, b"\xFF\xD8\xFF\xE0").err(), Some(BROKEN));
        assert_eq!(write_again(GIF, b"GIF89a").err(), Some(BROKEN));
        let half = encode(PNG, &photo(50, 50), None).unwrap();
        assert!(write_again(PNG, &half[..half.len() / 2]).is_err());

        // A few bytes that claim 15,000 x 15,000 pixels.
        let mut bomb = encode(PNG, &photo(1, 1), None).unwrap();
        bomb[16..20].copy_from_slice(&15_000u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&15_000u32.to_be_bytes());
        let sum = crc(&bomb[12..29]);
        bomb[29..33].copy_from_slice(&sum.to_be_bytes());
        assert_eq!(write_again(PNG, &bomb).err(), Some(TOO_MANY_PIXELS));
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg())
            })
        })
    }
}
