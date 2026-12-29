# Data

Everything that differs between launchers and devices is here, not in the code. The files hold names, paths and rules. They contain no games, BIOS files or artwork.

| Place | Holds |
| --- | --- |
| `rules/<id>.toml` | One target: where files go, what it keeps, how to recognise it |
| `products.toml` | Signs of products the app recognises but can't write for |
| `folders/*.tsv` | Console folders, accepted file types and emulators of a target |
| `systems.tsv` | The app's own console ids and names |
| Other tables | Facts about BIOS files, emulators and arcade sets. [SOURCES.md](SOURCES.md) says where they come from |

## Add a target

1. Copy the closest file in `rules/`. The file name without `.toml` is the `id`.
2. Read the launcher's source or documents. Put each public link you used into `sources`. Prefer links to a fixed commit.
3. Fill in the keys below. Leave out what doesn't apply. If no source settles something, write it into `not_established` instead of guessing.
4. Set `folders` to a table in `folders/`, or to `vault` for the app's own console ids.
5. Run `cargo test -p formats rules`. An error names the file and the problem. No code has to change if a writer fits.

Leave out `tried` until someone has used the export on the real thing. Then add `version`, `device`, `date` and `by`.

## Keys

`crates/formats/src/rules.rs` explains every key. These need the most care:

| Key | Meaning |
| --- | --- |
| `writer` | `gamelist`, `playlist`, `imgs-folder`, `minui`, `muos` or `folders` |
| `roms.path` | Console folder for games. `roms.discs` says how a game with several discs is placed |
| `lists` | Places of the game list. The first one that exists is updated, otherwise the first is created |
| `media` | One line for each kind of picture, video or document, in the order of filling. `from` names the vault's kinds, best first. A slot with `guessed = true` doesn't say what its picture shows |
| `media_not_kept` | The vault's kinds without a slot. Each kind is either here or in `media` |
| `fields` | Details the target keeps, with its own names. A missing one is reported as lost. `changed` says what happens to the value, `file` where it goes instead of the list |
| `saves` | Folders with saved games, which the app never changes. Name the games' folder too if saves lie beside the games |
| `retroarch` | Folder of RetroArch's own settings, if the product comes with RetroArch and the folder can be reached from the root |
| `pending_edits` | Folders with edits the launcher hasn't put into its list yet |
| `delete`, `create` | Caches to delete, and empty files the target needs |
| `close`, `before` | Programs the app checks for, and what only the person can do first |
| `steps`, `help` | What is left to do on the device, three at most, and tips for games that don't show up |
| `detect` | Signs of the target. One complete sign is enough |

## Paths

Paths start at the export root, the folder or card that a person chooses. The first comment of each file names it. They use `/` and these placeholders:

| Placeholder | Example for `Sea/Voyage.chd` |
| --- | --- |
| `{folder}` | `psx`, the console folder |
| `{dir}` | `Sea/`, or nothing for a game that isn't in a subfolder |
| `{stem}` | `Voyage`. A folder that stands for a game keeps its type: `Orbit.m3u` |
| `{file}` | `Voyage.chd` |
| `{ext}` | `png`, the type of the written file |
| `{title}` | The title with characters such as `&` and `:` replaced by `_` |
| `{libretro}` | `Sony - PlayStation`, the console in the libretro database |

A few targets have their own: `{catalogue}` a console in muOS, `{tag}` the short name in a MinUI folder.
