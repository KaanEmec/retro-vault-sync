//! Pictures, videos and manuals of a game: small versions for the screen, and files that the
//! person adds.

use crate::catalog::files::{FileKind, StoredFile};
use crate::catalog::releases::NewMedia;
use crate::error::IoPath;
use crate::export::artwork::{self, Fitted};
use crate::progress::Progress;
use crate::vault::{Vault, media_folder};
use crate::{Error, Result, copy, hash};
use formats::model::MediaType;
use formats::rules::MediaSlot;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Width and height of a picture, read from its first bytes, whatever its name. `None` for a
/// file that is no picture or can't be read.
pub fn size(path: &Path) -> Option<(u32, u32)> {
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    reader.into_dimensions().ok()
}

/// How many pixels a picture has.
pub(crate) fn pixels(path: &Path) -> Option<u64> {
    size(path).map(|(width, height)| u64::from(width) * u64::from(height))
}

/// Longest side of a small picture. Enough for the cover grid on a dense screen.
const SMALL: u32 = 400;

/// The file to show for a picture in a list: a small copy in the vault's cache, or the
/// original when that is small already.
pub fn small(vault: &Vault, file: &StoredFile) -> Result<PathBuf> {
    let original = vault.resolve(&file.path)?;
    let slot = MediaSlot {
        name: "small".into(),
        from: Vec::new(),
        path: String::new(),
        guessed: false,
        formats: ["jpg", "png", "webp", "gif", "bmp"].map(String::from).to_vec(),
        max: Some([SMALL, SMALL]),
        canvas: None,
        turned_into: Vec::new(),
    };
    let content = match &file.sha256 {
        Some(sha256) => sha256.clone(),
        None => format!("{} {} {}", file.id, file.size, file.mtime),
    };
    let cache = vault.resolve("cache")?;
    match artwork::fit(&original, &content, MediaType::Cover, &slot, &cache)? {
        Fitted::Original { .. } => Ok(original),
        Fitted::Converted { path, .. } => Ok(path),
    }
}

/// Removes all small and converted pictures. They are made again when they are needed.
pub fn clear_cache(vault: &Vault) -> Result<()> {
    let folder = vault.resolve("cache/artwork")?;
    if folder.exists() { fs::remove_dir_all(&folder).at(&folder) } else { Ok(()) }
}

/// Copies a file of the person into the vault and links it to a game. Refused when the content
/// isn't what `kind` needs, whatever the name says.
pub fn add(
    vault: &Vault,
    release: i64,
    kind: MediaType,
    path: &Path,
    progress: &dyn Progress,
) -> Result<()> {
    let found = vault.catalog.releases(&[release])?.pop();
    let game = found.ok_or_else(|| Error::Refused("this game is no longer in the vault".into()))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let extension = content_type(path, kind)?.ok_or_else(|| {
        let wanted = match kind {
            MediaType::Video => "a video",
            MediaType::Manual => "a PDF or CBZ manual",
            _ => "a picture",
        };
        Error::Refused(format!("{name} is not {wanted}. Choose another file."))
    })?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    // A name from another system may hold what the catalog can't store.
    let stem = stem.replace(['\\', ':'], "_");
    let wanted = format!("{}/{stem}.{extension}", media_folder(&game.system, kind));
    let sha256 = hash::sha256(path, progress)?;
    let file = copy::add(vault, path, &sha256, FileKind::Media, &wanted, progress)?;
    let media = NewMedia::named(file, kind, &name, None);
    vault.catalog.add_own_media(release, &media)?;
    Ok(())
}

/// The file type that the content has, or `None` when it can't be used as `kind`.
pub(crate) fn content_type(path: &Path, kind: MediaType) -> Result<Option<&'static str>> {
    let mut head = Vec::new();
    File::open(path).at(path)?.take(16).read_to_end(&mut head).at(path)?;
    let is_zip = head.starts_with(b"PK\x03\x04");
    let is_comic = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cbz"));
    Ok(match kind {
        MediaType::Video => match &head[..] {
            [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("mp4"),
            [0x1a, 0x45, 0xdf, 0xa3, ..] => Some("mkv"),
            [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' ', ..] => Some("avi"),
            _ => None,
        },
        MediaType::Manual if head.starts_with(b"%PDF") => Some("pdf"),
        MediaType::Manual if is_zip && is_comic => Some("cbz"),
        MediaType::Manual => None,
        _ => artwork::picture_type(path).ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{game, put, vault};

    #[test]
    fn a_small_picture_is_made_once_and_the_original_stays() {
        let (_dir, vault) = vault();
        let bytes = fixtures::png(900, 600, [10, 90, 160]);
        let id = put(&vault, FileKind::Media, "media/nes/covers/a.png", &bytes);
        let file = vault.catalog.files(&[id]).unwrap().remove(0);
        let path = small(&vault, &file).unwrap();
        assert!(path.starts_with(vault.root().join("cache")));
        assert_eq!(image::image_dimensions(&path).unwrap(), (400, 267));
        assert_eq!(small(&vault, &file).unwrap(), path);
        assert_eq!(fs::read(vault.resolve(&file.path).unwrap()).unwrap(), bytes);

        clear_cache(&vault).unwrap();
        assert!(!path.exists());
        assert_eq!(small(&vault, &file).unwrap(), path);
    }

    #[test]
    fn a_text_file_named_png_is_refused_and_leaves_nothing_behind() {
        let (dir, vault) = vault();
        let id = vault.catalog.add_release(&game("nes", "Orbit")).unwrap();
        fixtures::write(dir.path(), "Orbit.png", b"not a picture");
        let picture = dir.path().join("Orbit.png");
        for kind in [MediaType::Cover, MediaType::Video, MediaType::Manual] {
            let result = add(&vault, id, kind, &picture, &());
            assert!(matches!(result, Err(Error::Refused(_))), "{result:?}");
        }
        assert_eq!(vault.catalog.file_count().unwrap(), 0);
    }

    #[test]
    fn an_added_cover_is_named_after_its_content_and_keeps_the_first_as_main() {
        let (dir, vault) = vault();
        let id = vault.catalog.add_release(&game("nes", "Orbit")).unwrap();
        for (name, colour) in [("one.jpg", [1, 2, 3]), ("two.png", [4, 5, 6])] {
            fixtures::write(dir.path(), name, &fixtures::png(8, 8, colour));
            add(&vault, id, MediaType::Cover, &dir.path().join(name), &()).unwrap();
        }
        let release = vault.catalog.releases(&[id]).unwrap().remove(0);
        let covers: Vec<_> =
            release.media.iter().map(|m| (m.file.path.as_str(), m.is_main)).collect();
        assert_eq!(
            covers,
            [("media/nes/covers/one.png", true), ("media/nes/covers/two.png", false)]
        );
    }
}
