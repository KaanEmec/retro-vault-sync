use super::*;
use image::{Rgb, RgbImage};
use tempfile::TempDir;

struct Bench {
    folder: TempDir,
}

impl Bench {
    fn new() -> Bench {
        Bench { folder: tempfile::tempdir().unwrap() }
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn fit(&self, original: &Path, kind: MediaType, slot: &MediaSlot) -> Result<Fitted> {
        let digest = std::fs::read(original).map(sha256_of).unwrap_or_default();
        fit(original, &digest, kind, slot, &self.folder.path().join("cache"))
    }

    /// Converts and reads the result back.
    fn converted(&self, original: &Path, kind: MediaType, slot: &MediaSlot) -> (RgbaImage, String) {
        let Fitted::Converted { path, ext, .. } = self.fit(original, kind, slot).unwrap() else {
            panic!("not converted");
        };
        let bytes = std::fs::read(path).unwrap();
        let format = image::guess_format(&bytes).unwrap();
        assert_eq!(format.extensions_str()[0], ext);
        (image::load_from_memory(&bytes).unwrap().into_rgba8(), ext)
    }
}

fn slot(formats: &[&str], max: Option<[u32; 2]>, canvas: Option<[u32; 2]>) -> MediaSlot {
    MediaSlot {
        name: "art".into(),
        from: vec![MediaType::Cover],
        path: "Imgs/{stem}.{ext}".into(),
        guessed: false,
        formats: formats.iter().map(|f| f.to_string()).collect(),
        max,
        canvas,
        turned_into: Vec::new(),
    }
}

fn small_screen() -> MediaSlot {
    slot(&["png"], Some([250, 360]), None)
}

fn encoded(picture: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture.into().write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

fn plain(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
    encoded(RgbImage::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, 90])), format)
}

#[test]
fn a_large_cover_fits_a_small_screen_with_the_same_ratio() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(1000, 1400, ImageFormat::Png));
    let (picture, ext) = bench.converted(&cover, MediaType::Cover, &small_screen());
    assert_eq!((picture.dimensions(), ext.as_str()), ((250, 350), "png"));
}

#[test]
fn a_jpeg_named_png_is_written_as_a_real_png() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(100, 140, ImageFormat::Jpeg));
    let (picture, ext) = bench.converted(&cover, MediaType::Cover, &small_screen());
    assert_eq!((picture.dimensions(), ext.as_str()), ((100, 140), "png"));
}

#[test]
fn a_fitting_picture_is_copied_under_its_real_type_and_never_enlarged() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(100, 140, ImageFormat::Jpeg));
    let fitted =
        bench.fit(&cover, MediaType::Cover, &slot(&["png", "jpg"], Some([640, 640]), None));
    assert_eq!(fitted.unwrap(), Fitted::Original { ext: "jpg".into() });
}

#[test]
fn the_same_export_again_converts_no_picture_and_leaves_originals_alone() {
    let bench = Bench::new();
    let bytes = plain(600, 800, ImageFormat::Png);
    let cover = bench.file("cover.png", &bytes);
    let digest = "0f".repeat(32);
    let cache = bench.folder.path().join("cache");
    let run = |slot: &MediaSlot| fit(&cover, &digest, MediaType::Cover, slot, &cache).unwrap();

    let Fitted::Converted { fresh: true, path, .. } = run(&small_screen()) else {
        panic!("not made")
    };
    let keep = slot(&["png"], None, None);
    assert_eq!(run(&keep), Fitted::Original { ext: "png".into() });
    assert_eq!(std::fs::read(&cover).unwrap(), bytes);

    // A cache hit does not even read the original.
    std::fs::remove_file(&cover).unwrap();
    assert_eq!(run(&small_screen()), Fitted::Converted { path, ext: "png".into(), fresh: false });
    assert_eq!(run(&keep), Fitted::Original { ext: "png".into() });
}

#[test]
fn another_size_is_another_cache_entry() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(600, 800, ImageFormat::Png));
    let (first, _) = bench.converted(&cover, MediaType::Cover, &small_screen());
    let small = slot(&["png"], Some([60, 80]), None);
    let (second, _) = bench.converted(&cover, MediaType::Cover, &small);
    assert_ne!(first.dimensions(), second.dimensions());
}

#[test]
fn a_portrait_cover_is_centred_on_a_transparent_4_to_3_canvas() {
    let bench = Bench::new();
    let cover = bench.file("cover.jpg", &plain(300, 400, ImageFormat::Jpeg));
    let anbernic = slot(&["png"], None, Some([320, 240]));
    let (picture, _) = bench.converted(&cover, MediaType::Cover, &anbernic);
    assert_eq!(picture.dimensions(), (320, 240));
    assert_eq!(picture.get_pixel(0, 0)[3], 0);
    assert_eq!(picture.get_pixel(160, 0)[3], 255);
    assert_eq!(picture.get_pixel(69, 120)[3], 0);
    assert_eq!(picture.get_pixel(70, 120)[3], 255);
}

#[test]
fn a_small_cover_is_padded_but_not_enlarged_for_garlic() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(200, 300, ImageFormat::Png));
    let garlic = slot(&["png"], Some([340, 480]), Some([640, 480]));
    let (picture, _) = bench.converted(&cover, MediaType::Cover, &garlic);
    assert_eq!(picture.dimensions(), (640, 480));
    let shown = picture.pixels().filter(|p| p[3] > 0).count();
    assert_eq!(shown, 200 * 300);
}

/// A JPEG whose EXIF data says it lies on its side.
fn sideways(w: u32, h: u32) -> Vec<u8> {
    let mut jpeg = plain(w, h, ImageFormat::Jpeg);
    let mut exif = b"Exif\0\0II*\0".to_vec();
    exif.extend([8, 0, 0, 0, 1, 0]); // offset, one entry
    exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]); // orientation = 6
    exif.extend([0; 4]);
    let mut segment = vec![0xff, 0xe1, 0, exif.len() as u8 + 2];
    segment.extend(exif);
    jpeg.splice(2..2, segment);
    jpeg
}

#[test]
fn exif_rotation_is_applied_even_when_the_size_already_fits() {
    let bench = Bench::new();
    let photo = bench.file("photo.jpg", &sideways(40, 20));
    let (picture, ext) =
        bench.converted(&photo, MediaType::Cover, &slot(&["jpg", "png"], None, None));
    assert_eq!((picture.dimensions(), ext.as_str()), ((20, 40), "jpg"));
}

#[test]
fn transparency_survives_resizing_without_a_dark_fringe() {
    let bench = Bench::new();
    let art = RgbaImage::from_fn(400, 200, |x, _| {
        if x < 200 { Rgba([255, 255, 255, 255]) } else { Rgba([0, 0, 0, 0]) }
    });
    let logo = bench.file("logo.png", &encoded(art, ImageFormat::Png));
    let box_art = slot(&["jpg", "png"], Some([101, 101]), None);
    let (picture, ext) = bench.converted(&logo, MediaType::Cover, &box_art);
    assert_eq!(ext, "png");
    assert!(picture.pixels().any(|p| p[3] == 0));
    assert!(picture.pixels().filter(|p| p[3] > 8).all(|p| p[0] > 240), "fringe");
}

#[test]
fn transparent_borders_are_cut_from_logos_only() {
    let bench = Bench::new();
    let art = RgbaImage::from_fn(100, 100, |x, y| {
        let inside = (20..60).contains(&x) && (40..60).contains(&y);
        Rgba([200, 10, 10, if inside { 255 } else { 0 }])
    });
    let logo = bench.file("logo.png", &encoded(art, ImageFormat::Png));
    let any = slot(&["png"], None, None);
    let (picture, _) = bench.converted(&logo, MediaType::Logo, &any);
    assert_eq!(picture.dimensions(), (40, 20));
    let cover = bench.fit(&logo, MediaType::Cover, &any).unwrap();
    assert_eq!(cover, Fitted::Original { ext: "png".into() });
}

fn huge_png() -> Vec<u8> {
    let mut png = plain(2, 2, ImageFormat::Png);
    png[16..20].copy_from_slice(&50_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&50_000u32.to_be_bytes());
    let crc = crc32fast::hash(&png[12..29]).to_be_bytes();
    png[29..33].copy_from_slice(&crc);
    png
}

#[test]
fn empty_broken_and_enormous_pictures_are_refused() {
    let bench = Bench::new();
    let png = plain(300, 300, ImageFormat::Png);
    let jpeg = plain(300, 300, ImageFormat::Jpeg);
    for (name, bytes, why) in [
        ("empty.png", &[][..], "empty"),
        ("page.png", b"<!DOCTYPE html><title>404</title>", "not a picture"),
        ("cut.png", &png[..png.len() / 2], "damaged"),
        ("cut.jpg", &jpeg[..jpeg.len() / 2], "damaged"),
        ("huge.png", &huge_png(), "too large"),
        ("dot.png", &plain(1, 1, ImageFormat::Png), "single dot"),
    ] {
        let path = bench.file(name, bytes);
        let error = bench.fit(&path, MediaType::Cover, &small_screen()).unwrap_err().to_string();
        assert!(error.contains(why) && error.contains(name), "{name}: {error}");
    }
}

#[test]
fn videos_and_manuals_are_copied_unchanged() {
    let bench = Bench::new();
    for (name, kind, ext) in
        [("clip.MP4", MediaType::Video, "mp4"), ("book.pdf", MediaType::Manual, "pdf")]
    {
        let path = bench.file(name, b"invented");
        let fitted = bench.fit(&path, kind, &small_screen()).unwrap();
        assert_eq!(fitted, Fitted::Original { ext: ext.into() });
    }
}

#[test]
fn a_cached_picture_that_a_power_cut_damaged_is_made_again() {
    let bench = Bench::new();
    for (format, wanted) in [(ImageFormat::Png, "png"), (ImageFormat::Jpeg, "jpg")] {
        let cover = bench.file(&format!("cover.{wanted}"), &plain(1000, 1400, format));
        let slot = slot(&[wanted], Some([250, 360]), None);
        let make = || match bench.fit(&cover, MediaType::Cover, &slot).unwrap() {
            Fitted::Converted { path, fresh, .. } => (path, fresh),
            other => panic!("{other:?}"),
        };
        let (path, _) = make();
        let whole = std::fs::read(&path).unwrap();
        assert!(!make().1, "a good one is used again");
        let half = whole.len() / 2;
        for damaged in [&[][..], &whole[..half], &[&whole[..half], &vec![0; half]].concat()] {
            std::fs::write(&path, damaged).unwrap();
            assert!(make().1);
            assert!(std::fs::read(&path).unwrap() == whole);
        }
    }
}

#[test]
fn an_empty_note_about_an_original_is_not_believed() {
    let bench = Bench::new();
    let cover = bench.file("cover.png", &plain(100, 140, ImageFormat::Png));
    let original = Fitted::Original { ext: "png".into() };
    assert_eq!(bench.fit(&cover, MediaType::Cover, &small_screen()).unwrap(), original);
    let folders = std::fs::read_dir(bench.folder.path().join("cache/artwork")).unwrap();
    for folder in folders {
        for note in std::fs::read_dir(folder.unwrap().path()).unwrap() {
            std::fs::write(note.unwrap().path(), b"").unwrap();
        }
    }
    assert_eq!(bench.fit(&cover, MediaType::Cover, &small_screen()).unwrap(), original);
}

#[test]
fn one_picture_that_goes_to_many_places_at_once_never_fails() {
    let bench = Bench::new();
    let converted = bench.file("large.png", &plain(300, 420, ImageFormat::Png));
    let kept = bench.file("small.png", &plain(100, 140, ImageFormat::Png));
    for _ in 0..20 {
        for picture in [&converted, &kept] {
            let start = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        start.wait();
                        bench.fit(picture, MediaType::Cover, &small_screen()).unwrap();
                    });
                }
            });
        }
        std::fs::remove_dir_all(bench.folder.path().join("cache")).unwrap();
    }
}
