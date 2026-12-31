//! Which details each target keeps: the table of the research, and where the rules differ from it.

use formats::model::Field::{self, *};
use formats::rules;
use std::collections::BTreeSet;

const RESEARCH: &str = include_str!("data/kept-fields.tsv");

/// What the table says about a product. Its columns name only these details.
fn research(product: &str) -> BTreeSet<Field> {
    let mut rows = RESEARCH.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>());
    let row = rows.find(|row| row[1].split(' ').any(|p| p == product));
    let row = row.unwrap_or_else(|| panic!("{product} has no row"));
    let columns: [&[Field]; 6] = [
        &[Title],
        &[Description],
        &[ReleaseDate, Genre, Players],
        &[Rating],
        &[Favorite],
        &[PlayCount],
    ];
    let mut kept = BTreeSet::new();
    for (cell, fields) in row[2..].iter().zip(columns) {
        match *cell {
            "no" => {}
            "genre only" => kept.extend([Genre]),
            "without players" => kept.extend([ReleaseDate, Genre]),
            _ => kept.extend(fields),
        }
    }
    kept
}

struct Correction {
    products: &'static str,
    added: &'static [Field],
    removed: &'static [Field],
    why: &'static str,
    source: &'static str,
}

const NO_COLUMN: &str =
    "The table has no column for these details. The launcher's own list has them.";
const DEVICE_LIST: &str = "The device keeps favourites in a list of its own, which is only read.";
const DOT: &str = "map.txt hides an entry whose title starts with a dot.";

/// The details of EmulationStation without a column in the table.
macro_rules! emulationstation {
    ($($more:ident),*) => {
        &[Developer, Publisher, Hidden, KidGame, LastPlayed, $($more),*]
    };
}

#[rustfmt::skip]
const CORRECTIONS: &[Correction] = &[
    Correction {
        products: "es-de emudeck retrodeck",
        added: emulationstation![SortTitle, Completed, Broken, PlayTime, Emulator], removed: &[], why: NO_COLUMN,
        source: "https://gitlab.com/es-de/emulationstation-de/-/blob/6cfa6f8d830fe913e30112e9041d62bb185d4741/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "retropie",
        added: emulationstation![SortTitle], removed: &[], why: NO_COLUMN,
        source: "https://github.com/RetroPie/EmulationStation/blob/39918a6871e6d4ad7f02618e643e166a82cc70ff/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "batocera",
        added: emulationstation![SortTitle, Series, Region, Language, PlayTime, Emulator, Core], removed: &[], why: NO_COLUMN,
        source: "https://github.com/batocera-linux/batocera-emulationstation/blob/b879b3ab91d96a340c0196694fd56576b5412e3f/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "retrobat",
        added: emulationstation![SortTitle, Series, Region, Language, PlayTime, Emulator, Core], removed: &[], why: NO_COLUMN,
        source: "https://github.com/RetroBat-Official/emulationstation/blob/db10c3caccdbdb70a0f12ff699665d14d672de57/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "knulli",
        added: emulationstation![Series, Region, Language, PlayTime, Emulator, Core], removed: &[],
        why: "As Batocera, but the line for the sort title is commented out.",
        source: "https://github.com/knulli-cfw/batocera-emulationstation/blob/f7c5ae103815761ccd34bc55b021c6e150442c96/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "arkos darkos",
        added: emulationstation![Emulator, Core], removed: &[], why: NO_COLUMN,
        source: "https://github.com/christianhaitian/EmulationStation-fcamod/blob/189b9f8266d3cfd4d9d03484451d7a0eaaadfdca/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "rocknix",
        added: emulationstation![SortTitle, Series, Region, Language, PlayTime], removed: &[],
        why: "No column. The emulator is chosen on the system partition, which a card doesn't show.",
        source: "https://github.com/ROCKNIX/emulationstation-next/blob/dbeda55f43e124463ee61246563dfdfa67a87423/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "amberelec",
        added: emulationstation![SortTitle, Series, Region, Language, PlayTime], removed: &[],
        why: "No column. The emulator is chosen on the system partition, which a card doesn't show.",
        source: "https://github.com/AmberELEC/emulationstation/blob/e3846751ce50fdced1f2bbd7a5bb51f4da2e7007/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "emuelec",
        added: emulationstation![SortTitle, Series, Region, Language, PlayTime], removed: &[],
        why: "No column. The emulator is chosen on the system partition, which a card doesn't show.",
        source: "https://github.com/EmuELEC/emuelec-emulationstation/blob/3de652c69481de5fad2178ceebb9470950b3e683/es-app/src/MetaData.cpp",
    },
    Correction {
        products: "recalbox",
        added: &[Developer, Publisher, Hidden, LastPlayed, Region, PlayTime, Emulator, Core], removed: &[],
        why: "No column. Recalbox has no sort title and no kid game flag.",
        source: "https://gitlab.com/recalbox/recalbox/-/blob/2e816090adaf7c52474598d20b9af79079aed10f/projects/frontend/es-app/src/games/MetadataDescriptor.cpp",
    },
    Correction {
        products: "retroarch lakka",
        added: &[], removed: &[Favorite],
        why: "Favourites are in content_favorites.lpl, which belongs to the device.",
        source: "https://github.com/libretro/RetroArch/blob/v1.22.2/file_path_special.h",
    },
    Correction {
        products: "retroarch lakka",
        added: &[], removed: &[PlayCount],
        why: "Play counts and times are in .lrtl files, which belong to the device.",
        source: "https://github.com/libretro/RetroArch/blob/v1.22.2/runtime_file.c",
    },
    Correction {
        products: "onion",
        added: &[], removed: &[Favorite], why: DEVICE_LIST,
        source: "https://github.com/OnionUI/Onion/blob/07505ea58c7bba698d6b9220ff43946a43cac76b/static/build/App/romscripts/favorites/favfix.sh",
    },
    Correction {
        products: "spruceos",
        added: &[], removed: &[Favorite], why: DEVICE_LIST,
        source: "https://github.com/spruceUI/spruceOS/blob/0b785e136b81d9065521f2924d16f9e6f95c8fcf/App/PyUI/main-ui/menus/games/utils/favorites_manager.py",
    },
    Correction {
        products: "crossmix",
        added: &[], removed: &[Favorite], why: DEVICE_LIST,
        source: "https://github.com/cizia64/CrossMix-OS/blob/206d612fdef83972ed54a17de955125d0c0b3528/Apps/SystemTools/Menu/TOOLS/Favorites%20-%20Sort.sh",
    },
    Correction {
        products: "trimui",
        added: &[], removed: &[Favorite], why: DEVICE_LIST,
        source: "https://github.com/rulerofoz/AnotherStockMix/blob/a8f7628818df9a8c1e6c265988913b5bf1f2ac21/Apps/SortFavoriteList/launch.sh",
    },
    Correction {
        products: "nextui",
        added: &[Hidden], removed: &[Favorite],
        why: "map.txt hides an entry whose title starts with a dot. No collection is written for favourites.",
        source: "https://github.com/LoveRetro/NextUI/blob/b6ec1343c0a2636ddaf2502fde52cff237c67377/workspace/all/nextui/nextui.c",
    },
    Correction {
        products: "minui pakui",   // PakUI runs MinUI's launcher and has no source of its own for it
        added: &[Hidden], removed: &[], why: DOT,
        source: "https://github.com/shauninman/MinUI/blob/dbf89435a5179788418ff3573042cf9c7e75d9e0/workspace/all/minui/minui.c",
    },
    Correction {
        products: "myminui",
        added: &[Hidden], removed: &[], why: DOT,
        source: "https://github.com/Turro75/MyMinUI/blob/2d73a4662cd5d07bbd1127a62394106b1f141de9/workspace/all/minui/minui.c",
    },
    Correction {
        products: "allium",
        added: &[Developer, Publisher], removed: &[],
        why: "No column. Allium's list reader takes both.",
        source: "https://github.com/goweiwen/Allium/blob/a82a8a722792e140c4dfbb4b1864a23c95949e81/crates/allium-launcher/src/entry/gamelist.rs",
    },
    Correction {
        products: "pegasus",
        added: &[SortTitle, Developer, Publisher], removed: &[], why: NO_COLUMN,
        source: "https://github.com/mmatyas/pegasus-frontend/blob/3702598cf973c9573645b0ea732abad004427dc3/src/backend/providers/pegasus_metadata/PegasusMetadata.cpp",
    },
    Correction {
        products: "pegasus",
        added: &[], removed: &[Favorite],
        why: "Favourites are in favorites.txt in Pegasus's settings, which belong to the person who plays.",
        source: "https://github.com/mmatyas/pegasus-frontend/blob/3702598cf973c9573645b0ea732abad004427dc3/src/backend/Paths.cpp",
    },
    Correction {
        products: "romm",
        added: &[SortTitle, Developer, Publisher, Series, Region, Language], removed: &[], why: NO_COLUMN,
        source: "https://github.com/rommapp/romm/blob/5c58486bfbf647878f23812c6e1919d7b63fe6ed/backend/handler/metadata/gamelist_handler.py",
    },
    Correction {
        products: "garlicos",
        added: &[Title], removed: &[],
        why: "GarlicOS names arcade sets in mame.csv.",
        source: "https://github.com/skyzyx/rg35xx-garlicos-macos-instructions/blob/1eadfe01d13f4c4dbd2b840a1c019a8948507e31/cleanup-mame-csv.sh",
    },
    Correction {
        products: "hyperspin",
        added: &[Publisher, AgeRating, Hidden], removed: &[], why: NO_COLUMN,
        source: "https://hyperspin-fe.com/forums/topic/40147-create-xml-for-arcade-games",
    },
    Correction {
        products: "retrofe",
        added: &[Developer, Publisher, AgeRating, Hidden], removed: &[], why: NO_COLUMN,
        source: "https://github.com/CoinOPS-Official/RetroFE/blob/fc730115e652aee790a7e9e712966f2fa080723f/RetroFE/Source/Database/MetadataDatabase.cpp",
    },
    Correction {
        products: "launchbox",
        added: &[SortTitle, Developer, Publisher, Series, AgeRating, Region, Hidden, Completed, Broken, PlayTime, LastPlayed],
        removed: &[], why: NO_COLUMN,
        source: "https://github.com/nixxou/Litebox/blob/b58e3b451fee22c728a7bbfbfa8a7275b5d84e63/Host/Data/GameStore.cs",
    },
    Correction {
        products: "attract-mode",
        added: &[AltTitles, Publisher, Series, Region, Language], removed: &[], why: NO_COLUMN,
        source: "https://github.com/mickelson/attract/blob/v2.7.0/src/fe_info.cpp",
    },
];

/// `https://github.com/owner/name`
fn repository(url: &str) -> &str {
    url.match_indices('/').nth(4).map_or(url, |(end, _)| &url[..end])
}

#[test]
fn kept_fields_are_those_of_the_research_table_with_listed_corrections() {
    for target in rules::all() {
        let mut expected = research(&target.product);
        for correction in CORRECTIONS {
            if correction.products.split(' ').any(|p| p == target.product) {
                expected.retain(|field| !correction.removed.contains(field));
                expected.extend(correction.added);
            }
        }
        let kept: BTreeSet<Field> = target.fields.keys().copied().collect();
        assert_eq!(kept, expected, "{}", target.id);
    }
}

#[test]
fn every_correction_changes_something_and_names_its_reason_and_a_source_of_the_rule_file() {
    for correction in CORRECTIONS {
        assert!(correction.why.ends_with('.'), "{}", correction.products);
        for product in correction.products.split(' ') {
            let table = research(product);
            assert!(correction.added.iter().all(|field| !table.contains(field)), "{product}");
            assert!(correction.removed.iter().all(|field| table.contains(field)), "{product}");
            for target in rules::all().iter().filter(|target| target.product == product) {
                let same = |source: &String| repository(source) == repository(correction.source);
                assert!(target.sources.iter().any(same), "{}: {}", target.id, correction.source);
            }
        }
    }
}
