# Data

Everything that differs between launchers and devices is here, not in the code. The files hold names, paths and rules. They contain no games, BIOS files or artwork.

| Place | Holds |
| --- | --- |
| `rules/<id>.toml` | One target: where files go, what it keeps, how to recognise it |
| `products.toml` | Signs of products the app recognises but can't write for |
| `folders/*.tsv` | Console folders, accepted file types and emulators of a target |
| `systems.tsv` | The app's own console ids and names |
| `library-systems.tsv` | What OpenEmu and Lutris call a console in their databases, with the vault's console for each. `note` says why `system` is empty: then the game file decides |
| `launchbox/*.tsv` | LaunchBox's platforms and their alternate names, image types and region folders, with the vault's console, kind and region for each. [LaunchBox tables](#launchbox-tables) explains them |
| `best-details.toml` | Which game database to believe for which detail, which databases copy from each other, and other names of one genre or maker |
| `online-ids.tsv` | Each console's id at the sites that the app asks online |
| Other tables | Facts about BIOS files, emulators and arcade sets. [SOURCES.md](SOURCES.md) says where they come from |

## Add a target

A target is one rule file. How much else you need depends on what you add:

| You add | Also needed |
| --- | --- |
| A variant of a target we have, such as another host | Nothing in code. Keep its `product` |
| Other console folder names | A [folder table](#folder-tables) and one line of code |
| Another program, with a new `product` | The lines in [A new product](#a-new-product) |

1. Copy the closest file in `rules/`. The file name without `.toml` is the `id`. Set `id`, `name`, `product`, `version` and `runs_on` (`windows`, `macos`, `linux`, `android`, `card` or `server`). Rewrite the comments at the top.
2. Read the launcher's source or documents. Put each public link you used into `sources`. Prefer links to a fixed commit. Check every line you copied against them.
3. Fill in the keys below. Leave out what doesn't apply. If no source settles something, write it into `not_established` instead of guessing.
4. Set `folders`: the table of a target with the same folder names, `vault` for the app's own console ids, or a new table.
5. Make the public pages again, then run the tests:

```sh
UPDATE_DOCS=1 cargo test -p formats --test docs
cargo test -p formats
```

An error names the file or the target and the problem. Run all of `cargo test -p formats`: it checks every rule file with real exports. Each target needs a folder for at least one of `psx`, `snes` and `arcade`.

Leave out `tried` until someone has used the export on the real thing. Then add it, and make the pages again:

```toml
[tried]
version = "4.3.1-1"
device = "the model you used"
date = "2027-01-31"
by = "your name or handle"
```

The test `every_target_starts_untried` in `crates/formats/src/rules/tests.rs` fails for the first such entry. Change it with the same commit. For a handheld, `crates/formats/tests/handheld_rules.rs` has a second check of this kind.

## Folder tables

A table is a file `folders/<name>.tsv` with tabs between the cells. The first line is this header, then one line for each console:

```text
system	folder	also	extensions	default_emulator	arcade_set	artwork	catalogue	note	emulators	emulator_note	former
```

Only `system` (an id from `systems.tsv`), `folder` and one of `default_emulator` and `emulator_note` must be filled. Keep the other tabs. A console with an empty `folder` is in the launcher's list, but no game of it starts there; `note` says why.

| Column | Meaning |
| --- | --- |
| `also` | Other folder names the launcher reads, with commas |
| `extensions` | File types it shows, with spaces, such as `.chd .cue`. Empty means any |
| `default_emulator`, `emulators` | As the launcher calls them. `emulators` with ` \| ` between them |
| `arcade_set` | The arcade set the emulator needs, such as `fbneo` |
| `artwork`, `catalogue` | Artwork folder if it has another name, and the muOS catalogue name |
| `emulator_note` | Needed when `default_emulator` is empty: why, or that it isn't known |
| `former` | Names of the folder in older versions, such as `gw before 8.4.1`, or other names that people give the same console, such as `Sega Mega Drive`. Imports read them, and an export uses such a folder when the usual one isn't there |
| `note` | Needed when two consoles share a folder: all but one of them say why |

A table has more than ten consoles. The larger tables here are built by `build/systems.py`; a table you write by hand stays as you wrote it.

`build/crosswalk-differences.tsv` lists where the tables differ from an earlier hand-made list of launcher names, with a reason for each row. `build/crosswalk.py` writes it.

A table also says what a folder name or a file type means in an import that the app doesn't recognise, but only when some product with this table has a sign: a `detect` in its rule file, or an entry in `products.toml`. Without one, the table serves only the export to its own target, so its names and file types change no import. `build/systems.py` leaves its names out of `systems.tsv` for the same reason.

Then add it to the `tables!` list in `crates/formats/src/systems.rs` and raise the count beside `TABLES`. The `true` or `false` says whether file types must match in upper and lower case.

## A new product

`product` names the software. A new one exports without code, except for these:

- A `gamelist` target reads and writes the tags of RetroPie unless its product has a line in `Dialect::of` in `crates/formats/src/gamelist/dialect.rs`.
- Add a row with the fields it keeps to `crates/formats/tests/data/kept-fields.tsv`. Other fields go into `CORRECTIONS` in `crates/formats/tests/kept_fields.rs`, with a source.
- With `roms.hide_discs`, add the id to `a_launcher_that_lists_every_disc_is_told_to_hide_them` in the same file.
- A server whose own settings name the folders, such as RomM, has a line in `server_layout` in `crates/formats/src/read/mod.rs`.
- The app can recognise it from `detect`, but can't import from it until `reader` in `crates/formats/src/read/mod.rs` names it.

## LaunchBox tables

The names that LaunchBox uses are in `launchbox/`, and `crates/formats/src/launchbox.rs` reads them. Each table has a header line and tabs between the cells. The first row for a console, kind or region is the one an export uses.

| Table | Columns |
| --- | --- |
| `platforms.tsv` | `platform`: LaunchBox's name, spelt as in its own list. `system`: the vault console. `note`: why `system` is empty, or what else the platform holds |
| `images.tsv` | `type`: an image type, which is also its folder. `kind`: the vault kind. A type that isn't here becomes `other` |
| `alternates.tsv` | `platform`: LaunchBox's name. `alternate`: another name for it in LaunchBox's own list, which finds a renamed platform. `system`: only where the platform's console is wrong for this name: the right one, or `ask`. An alternate of several platforms finds none, and one whose console a folder name contradicts is asked |
| `regions.tsv` | `folder`: a region folder below an image type. `region`: the vault region, or the same name when the vault has none |

A row without `system` makes the app ask the person. `cargo test -p formats launchbox_rules` checks the tables.

## Keys

`crates/formats/src/rules.rs` explains every key, and the modules of the writers explain their `options`. These need the most care:

| Key | Meaning |
| --- | --- |
| `writer` | `gamelist`, `playlist`, `imgs-folder`, `minui`, `muos`, `steam-rom-manager`, `hyperspin`, `retrofe`, `pegasus`, `attract-mode`, `launchbox` or `folders` |
| `roms.path` | Console folder for games. `roms.discs` says how a game with several discs is placed. With `roms.or_in_root` the console folders can lie in the root when the folder above them is missing. `roms.name_from_database` means that the launcher finds artwork by itself, so the export offers the names of the game database |
| `own_names` | Each person names the consoles, as in HyperSpin. An export then looks for the name of a console among the lists and pictures too, not only among the games |
| `lists` | Places of the game list. The first one that exists is updated, otherwise the first is created |
| `system_list` | A last place for the list, below `/` of a device whose home folder is the export root. It is read, never written |
| `game_lists` | Where each of the person's game lists goes: `path` with `{list}` for its name, `line` for each game (`{path}` below the root, `{root}` as the device names it, `{folder}`, `{entry}`), a path ending in `.lpl` for a RetroArch playlist, `switch` for the settings file that names the lists to show, `reserved` for names of the launcher's own files, `forbidden` for characters that make the launcher skip a list, `no_console_names` when it skips a list named like a console folder (any name of a row of the folder table; ES-DE systems outside it, such as steam, kodi, epic, lutris, ports and desktop, aren't checked), `longest_line` for the longest line in bytes it reads whole, `order` for what the launcher does instead of keeping a list's order, when a source says it. Or `none` with the reason a target can't take them. Every rule file says one or the other |
| `folder_lists` | Files in which the launcher keeps the folders it searches, one whole path on each line. The first one whose folder has the launcher's settings gets our console folders, and its other lines stay |
| `moved_by` | Settings of the launcher that can move a folder of this file: the setting's name and the folder |
| `kept_at_home` | Folders the launcher makes itself. Games in a folder without them, as on a memory card, mean that it uses the ones in the home folder |
| `start_partition` | A file on the partition the device starts from, where no games belong |
| `media` | One line for each kind of picture, video or document, in the order of filling. `from` names the vault's kinds, best first. A slot with `guessed = true` doesn't say what its picture shows. `turned_into` names the files the device makes out of our picture and shows instead. Where two games get the same path with `{stem}`, the export warns that they share a picture |
| `media_not_kept` | The vault's kinds without a slot. Each kind is either here or in `media`. A file without any `media` and `fields` is for a launcher that takes only games, and the report starts with that |
| `fields` | Details the target keeps, with its own names. A missing one is reported as lost. `changed` says what happens to the value, `file` where it goes instead of the list |
| `saves` | Folders with saved games, which the app never changes. Name the games' folder too if saves lie beside the games. Without it, nothing is searched and a backup says so |
| `saves_unconfirmed` | Folders below `saves` where no source settles what they hold, such as `saves/*/*` for standalone emulators. A folder that `saves` names inside one is taken. A backup of saves leaves them out and says so. `*` is any one folder |
| `console_emulator` | Where the emulator chosen for a whole console goes: `list` for ES-DE's tag in the game list, a `.conf` file for `key=value` lines, or an XML settings file with `<string>` entries. Leave out when no source says |
| `console_core_only` | `true` when a source shows only the core key for a whole console. Only the core is written then, and a name whose core doesn't tell it apart is offered for single games only |
| `retroarch` | Folder of RetroArch's own settings, if the product comes with RetroArch and the folder can be reached from the root |
| `pending_edits` | Folders with edits the launcher hasn't put into its list yet |
| `delete`, `create` | Caches to delete, and empty files the target needs |
| `close`, `before` | Programs the app checks for, and what only the person can do first |
| `never_inside` | Signs of another program's own folder, such as Steam's `config/loginusers.vdf`. The export refuses a folder that has one or lies below one |
| `never_into` | Products from `products.toml` that only change as a whole, such as a CoinOPS pack. The export refuses a folder that holds one or lies in one |
| `most_games` | More games than the launcher handles well. The plan says so above it |
| `steps`, `list_steps`, `help` | What is left to do on the device, what is left only after a list changed, three at most together, and tips for games that don't show up |
| `file_systems` | What the card may have: `FAT32`, `exFAT`, `NTFS`, `ext4`, `btrfs`. Leave out for any |
| `detect` | Signs of the target. One complete sign is enough: all paths in `all` exist and none in `none`. `contains` asks for text in a file, `volume` for the drive's name or, with a `*`, the name of the root folder, `version_file` names the version. With `since` and `before` the sign doesn't fit a version outside that range, when the file names one |

## Paths

Paths start at the export root, the folder or card that a person chooses. The first comment of each file names it. They use `/` and these placeholders:

| Placeholder | Example for `Sea/Voyage.chd` |
| --- | --- |
| `{folder}` | `psx`, the console folder |
| `{dir}` | `Sea/`, or nothing for a game that isn't in a subfolder |
| `{stem}` | `Voyage`. A folder that stands for a game keeps its type: `Orbit.m3u` |
| `{file}` | `Voyage.chd` |
| `{ext}` | `png`, the type of the written file |
| `{title}` | The title with characters such as `&` and `:` replaced by `_`. For Steam ROM Manager, the title that Steam shows. For LaunchBox, the name that it looks for, with the ID of a game whose title others have too |
| `{libretro}` | `Sony - PlayStation`, the console in the libretro database |

A few targets have their own: `{catalogue}` a console in muOS, `{tag}` the short name in a MinUI folder.
