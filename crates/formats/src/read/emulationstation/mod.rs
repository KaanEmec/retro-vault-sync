//! Batocera, KNULLI, RetroBat, RetroPie, Recalbox, classic EmulationStation, ArkOS, dArkOS,
//! ROCKNIX, AmberELEC and EmuELEC. One reader for all: they differ in the layout, which comes from the
//! rule files, and in the list dialect.

mod choices;
mod collections;
pub(super) mod files;
mod games;
mod guess;
mod layout;
mod media;
mod recalbox;
mod systems_found;
#[cfg(test)]
mod tests;

use super::{ReadError, note};
use crate::detect::Found;
use crate::model::SourceLibrary;
use files::Files;
use layout::Layout;

/// The library of one of the products above.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = found.root.as_path();
    if let Err(e) = std::fs::read_dir(root) {
        return Err(ReadError::Unreadable { path: root.into(), problem: e.to_string() });
    }
    // Console folders with lists, copied out of some product.
    let is_copy = found.product == "gamelists";
    let product = if is_copy { guess::product(root) } else { &found.product };
    let (mut layout, users) = Layout::of(product, root);
    if is_copy {
        layout.for_copy(root);
    }
    let mut bases = vec![layout.home.as_path(), root];
    bases.extend(layout.disk.as_deref());
    let mut files = Files::new(&bases);
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..Default::default()
    };
    if users > 1 {
        let text = "Several users have RetroPie games here. Only the first one's are read. \
                    Choose the other user's home folder to import those.";
        library.notes.push(note("several-users", &layout.home, text));
    }

    let systems = systems_found::find(&layout, product, &mut files, &mut library);
    let removed = games::read(&layout, product, &systems, &mut files, &mut library);
    collections::read(&layout, &removed, &mut files, &mut library);
    if product == "recalbox" {
        recalbox::ask_for_version(root, &mut library);
    }
    library.system_paths.extend(layout.bios.filter(|bios| bios.is_dir()));
    Ok(library)
}
