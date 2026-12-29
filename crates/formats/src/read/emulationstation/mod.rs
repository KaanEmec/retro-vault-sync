//! Batocera, KNULLI, RetroBat, RetroPie, classic EmulationStation, ArkOS, dArkOS, ROCKNIX,
//! AmberELEC and EmuELEC. One reader for all: they differ in the layout, which comes from the
//! rule files, and in the list dialect.

mod choices;
mod collections;
mod files;
mod games;
mod layout;
mod media;
mod systems_found;
#[cfg(test)]
mod tests;

use crate::model::{Note, SourceLibrary};
use files::Files;
use layout::Layout;
use std::path::Path;

/// The library of one of the products above, found at `root`.
pub fn read(root: &Path, product: &str, version: Option<String>) -> SourceLibrary {
    let (layout, users) = Layout::of(product, root);
    let mut bases = vec![layout.home.as_path(), root];
    bases.extend(layout.disk.as_deref());
    let mut files = Files::new(&bases);
    let mut library = SourceLibrary { product: product.into(), version, ..Default::default() };
    if users > 1 {
        let text = "Several users have RetroPie games here. Only the first one's are read. \
                    Choose the other user's home folder to import those.";
        note(&mut library, "several-users", Some(&layout.home), text);
    }

    let found = systems_found::find(&layout, product, &mut files, &mut library);
    let removed = games::read(&layout, product, &found, &mut files, &mut library);
    collections::read(&layout, &removed, &mut files, &mut library);
    library.system_paths.extend(layout.bios.filter(|bios| bios.is_dir()));
    library
}

fn note(library: &mut SourceLibrary, code: &str, path: Option<&Path>, text: impl Into<String>) {
    let path = path.map(Path::to_path_buf);
    library.notes.push(Note { code: code.into(), path, text: text.into() });
}
