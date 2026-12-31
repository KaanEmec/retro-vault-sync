//! Pictures in the format and size a target can show. Originals are only read; converted
//! pictures live in the vault's cache and can be rebuilt.

use crate::error::IoPath;
use crate::hash::sha256_of;
use crate::{Error, Result};
use formats::model::MediaType;
use formats::rules::MediaSlot;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageFormat, ImageReader, Rgba, RgbaImage};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[cfg(test)]
mod tests;

/// Raise when the same input and slot would now give other bytes.
const VERSION: u32 = 1;
/// The pictures that can be read.
const TYPES: [(ImageFormat, &str); 5] = [
    (ImageFormat::Png, "png"),
    (ImageFormat::Jpeg, "jpg"),
    (ImageFormat::WebP, "webp"),
    (ImageFormat::Gif, "gif"),
    (ImageFormat::Bmp, "bmp"),
];
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PIXELS: u64 = 100_000_000;
const JPEG_QUALITY: u8 = 88;

/// What the writer copies to the destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fitted {
    /// The original, under this file type. The type says what the content really is.
    Original { ext: String },
    /// A picture in the cache. `fresh` when this call had to make it.
    Converted { path: PathBuf, ext: String, fresh: bool },
}

/// Fits `original` into `slot`. `sha256` is the original's digest from the catalog and
/// `cache` is the vault's cache folder.
pub fn fit(
    original: &Path,
    sha256: &str,
    kind: MediaType,
    slot: &MediaSlot,
    cache: &Path,
) -> Result<Fitted> {
    if matches!(kind, MediaType::Video | MediaType::Manual) {
        let ext = original.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        return Ok(Fitted::Original { ext });
    }
    let trim = trims(kind);
    let key = recipe(sha256, kind, slot);
    let folder = cache.join("artwork").join(&key[..2]);

    // Remembering "nothing to do" spares decoding the picture again.
    let verdict = folder.join(format!("{key}.original"));
    if let Ok(ext) = std::fs::read_to_string(&verdict)
        && TYPES.iter().any(|(_, known)| *known == ext)
    {
        return Ok(Fitted::Original { ext });
    }
    for ext in ["png", "jpg"] {
        let path = folder.join(format!("{key}.{ext}"));
        if is_whole(&path) {
            return Ok(Fitted::Converted { path, ext: ext.into(), fresh: false });
        }
    }

    let (mut picture, real, turned) = decode(original)?;
    let mut changed = turned;
    if trim && let Some(cut) = trimmed(&picture, original)? {
        picture = cut;
        changed = true;
    }
    let size = (picture.width(), picture.height());
    let limit = [slot.max, slot.canvas]
        .into_iter()
        .flatten()
        .fold((u32::MAX, u32::MAX), |(w, h), [mw, mh]| (w.min(mw), h.min(mh)));
    let fitted = scaled_down(size, limit);
    let accepts = |ext: &str| {
        slot.formats.iter().any(|f| f.eq_ignore_ascii_case(ext) || (ext == "jpg" && f == "jpeg"))
    };
    let right_size = fitted == size && slot.canvas.is_none_or(|[w, h]| size == (w, h));
    if !changed && right_size && accepts(real) {
        store(&folder, &verdict, real.as_bytes())?;
        return Ok(Fitted::Original { ext: real.into() });
    }

    if fitted != size {
        picture = resize(&picture, fitted);
    }
    let transparent = picture.color().has_alpha()
        && (slot.canvas.is_some_and(|[w, h]| fitted != (w, h))
            || picture.to_rgba8().pixels().any(|p| p[3] < 255));
    // The source's own type when it may stay, else the slot's first one we can write.
    let mut ext = [real]
        .into_iter()
        .filter(|real| accepts(real))
        .chain(slot.formats.iter().map(String::as_str))
        .find_map(|f| match f {
            "png" => Some("png"),
            "jpg" | "jpeg" => Some("jpg"),
            _ => None,
        })
        .ok_or_else(|| {
            Error::Invalid(format!(
                "{}: {} takes no type we can write",
                original.display(),
                slot.name
            ))
        })?;
    let padded = slot.canvas.is_some_and(|[w, h]| fitted != (w, h));
    if ext == "jpg" && (transparent || padded) && accepts("png") {
        ext = "png";
    }
    if let Some([w, h]) = slot.canvas {
        let mut canvas = RgbaImage::new(w, h);
        let (x, y) = ((w - fitted.0) / 2, (h - fitted.1) / 2);
        imageops::replace(&mut canvas, &picture.to_rgba8(), x.into(), y.into());
        picture = canvas.into();
    }

    let path = folder.join(format!("{key}.{ext}"));
    store(&folder, &path, &encode(picture, ext, original)?)?;
    Ok(Fitted::Converted { path, ext: ext.into(), fresh: true })
}

/// The real type of a picture that can be read to its end.
pub(crate) fn picture_type(path: &Path) -> Result<&'static str> {
    decode(path).map(|(_, real, _)| real)
}

/// What the first bytes of a picture say, without decoding it.
pub(super) fn type_inside(path: &Path) -> Option<&'static str> {
    let mut start = Vec::new();
    std::fs::File::open(path).ok()?.take(64).read_to_end(&mut start).ok()?;
    known_type(image::guess_format(&start).ok()?)
}

fn known_type(format: ImageFormat) -> Option<&'static str> {
    TYPES.iter().find(|(known, _)| *known == format).map(|(_, ext)| *ext)
}

/// Whether a picture in the cache has its end. A power cut can leave the name with only a part
/// of the bytes, or with zeros.
fn is_whole(path: &Path) -> bool {
    let mut end = [0; 12];
    let read = std::fs::File::open(path).and_then(|mut file| {
        file.seek(SeekFrom::End(-(end.len() as i64)))?;
        file.read_exact(&mut end)
    });
    read.is_ok() && (end == *b"\0\0\0\0IEND\xae\x42\x60\x82" || end.ends_with(&[0xff, 0xd9]))
}

/// Transparent borders are cut only from cut-out artwork.
fn trims(kind: MediaType) -> bool {
    matches!(kind, MediaType::Logo | MediaType::Box3d | MediaType::PhysicalMedia)
}

/// The same text as long as [`fit`] gives the same bytes.
pub(super) fn recipe(sha256: &str, kind: MediaType, slot: &MediaSlot) -> String {
    let trim = trims(kind);
    sha256_of(format!(
        "{VERSION} {sha256} {trim} {:?} {:?} {:?}",
        slot.formats, slot.max, slot.canvas
    ))
}

/// The upright picture, its real type, and whether the file said to turn it.
fn decode(path: &Path) -> Result<(DynamicImage, &'static str, bool)> {
    let refuse = |why: &str| Error::Invalid(format!("{}: {why}", path.display()));
    let length = std::fs::metadata(path).at(path)?.len();
    if length == 0 {
        return Err(refuse("the file is empty"));
    }
    if length > MAX_BYTES {
        return Err(refuse("the picture is too large"));
    }
    let bytes = std::fs::read(path).at(path)?;
    // Scraped `.png` files are often JPEG, and some are error pages.
    let format = image::guess_format(&bytes).map_err(|_| refuse("this is not a picture"))?;
    let real = known_type(format).ok_or_else(|| refuse("this kind of picture is not supported"))?;
    // The JPEG decoder accepts a cut file and shows the rest grey.
    if format == ImageFormat::Jpeg && last(&bytes, 0xd9) < last(&bytes, 0xda) {
        return Err(refuse("the picture is damaged (it ends early)"));
    }
    let broken = |e| refuse(&format!("the picture is damaged ({e})"));
    let mut decoder =
        ImageReader::with_format(Cursor::new(&bytes), format).into_decoder().map_err(broken)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(refuse("the picture is too large"));
    }
    if width <= 1 && height <= 1 {
        return Err(refuse("the picture is a single dot"));
    }
    let orientation = decoder.orientation().map_err(broken)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    picture.apply_orientation(orientation);
    let picture = if picture.color().has_alpha() {
        picture.into_rgba8().into()
    } else {
        picture.into_rgb8().into()
    };
    Ok((picture, real, orientation != image::metadata::Orientation::NoTransforms))
}

/// Where a JPEG marker last occurs.
fn last(jpeg: &[u8], marker: u8) -> Option<usize> {
    jpeg.windows(2).rposition(|w| w == [0xff, marker])
}

/// The picture without its transparent border, or `None` when it has none.
fn trimmed(picture: &DynamicImage, path: &Path) -> Result<Option<DynamicImage>> {
    let Some(pixels) = picture.as_rgba8() else { return Ok(None) };
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in pixels.enumerate_pixels() {
        if pixel[3] > 0 {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    if right == 0 {
        return Err(Error::Invalid(format!(
            "{}: the picture is fully transparent",
            path.display()
        )));
    }
    let whole = (left, top, right, bottom) == (0, 0, picture.width(), picture.height());
    Ok((!whole).then(|| picture.crop_imm(left, top, right - left, bottom - top)))
}

/// The largest size within `limit` that keeps the ratio. Never larger than `size`.
fn scaled_down((w, h): (u32, u32), (max_w, max_h): (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(max_w) / f64::from(w)).min(f64::from(max_h) / f64::from(h)).min(1.0);
    let side = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    (side(w), side(h))
}

fn resize(picture: &DynamicImage, (w, h): (u32, u32)) -> DynamicImage {
    if !picture.color().has_alpha() {
        return picture.resize_exact(w, h, FilterType::Lanczos3);
    }
    // Colours are weighted by opacity, or hidden pixels would leave a fringe.
    let mut weighted: ImageBuffer<Rgba<u16>, Vec<u16>> = picture.to_rgba16();
    for p in weighted.pixels_mut() {
        let alpha = u32::from(p[3]);
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * alpha / 65535) as u16;
        }
    }
    let mut small = imageops::resize(&weighted, w, h, FilterType::Lanczos3);
    for p in small.pixels_mut() {
        let alpha = u32::from(p[3]);
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * 65535).checked_div(alpha).unwrap_or(0).min(65535) as u16;
        }
    }
    DynamicImage::from(DynamicImage::from(small).into_rgba8())
}

/// Metadata and colour profiles are not carried over.
fn encode(picture: DynamicImage, ext: &str, original: &Path) -> Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    let written = if ext == "jpg" {
        // JPEG has no transparency: what shows through is black.
        let mut flat =
            RgbaImage::from_pixel(picture.width(), picture.height(), [0, 0, 0, 255].into());
        imageops::overlay(&mut flat, &picture.to_rgba8(), 0, 0);
        JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
            .encode_image(&DynamicImage::from(flat).into_rgb8())
    } else {
        picture.write_to(&mut bytes, ImageFormat::Png)
    };
    written.map_err(|e| Error::Invalid(format!("{}: {e}", original.display())))?;
    Ok(bytes.into_inner())
}

/// A cache entry appears complete or not at all. Threads that made the same one take turns, and
/// only the first writes it: Windows refuses to replace a file that another thread has open.
fn store(folder: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(folder).at(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder).at(folder)?;
    file.write_all(bytes).at(path)?;
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    if !std::fs::read(path).is_ok_and(|stored| stored == bytes) {
        file.persist(path).map_err(|e| e.error).at(path)?;
    }
    Ok(())
}
