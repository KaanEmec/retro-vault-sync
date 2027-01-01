# Architecture

Retro Vault Sync copies retro game libraries into one portable vault and generates ready-to-use libraries from it. This page says where code belongs. Keep it short and true. [How a game travels](docs/how-a-game-travels.md) follows one game through the functions.

```text
source ──reader──▶ SourceLibrary ──import──▶ vault ──export plan──▶ writer ──▶ destination
                   (formats)       (engine)  (engine)  (engine)     (formats)
```

| Place | Holds | Must not |
| --- | --- | --- |
| `crates/formats` | Readers, list writers, file name and descriptor parsers, lookups in `data/` | Know the vault, SQLite or Tauri. Write any file. |
| `crates/engine` | The vault, catalog, scanning, import, export. The only code that writes files. | Name a target, such as Onion, in its source. Differences belong in `data/rules/`. Only `import/source` and `import/titles` know launcher files by name: lists that are no unknown files, and menu caches in SQLite. |
| `crates/gamedb` | Builds the game database from DAT files (`data/gamedb/`), with the writer that `engine::reference::write` shares with added database files | Be linked into the app |
| `crates/fixtures` | Invented libraries and folder snapshots for tests | Contain anything from a real game |
| `crates/speed` | Measures the engine with an invented vault of 100,000 games | Be linked into the app |
| `src-tauri` | Thin commands and events between window and engine, and the `vault` address that serves pictures, also those of the source being imported (`source-<scan>-<picture>`, only files the scan found). `commands.rs` lists every command. `import.rs` maps the wizard's choices field by field onto the engine's and refuses any other field, and keeps the matches that were shown for the folders' systems; `review.rs` gives the wizard the games, matches and differences of a scan, and Undo this import | Hold logic |
| `src` | The Svelte 5 window | Touch files or decide rules |
| `data` | Rules, system names, folders, BIOS hashes, built by scripts in `data/build/` | Contain games, BIOS files or artwork |

## Principles

- The simplest clear solution. No trait with one implementation, no wrapper without a present need, no option nobody uses.
- Differences between targets are data. A new target is one TOML file in `data/rules/` and one folder table.
- Sources are only read. The engine writes below the vault or the chosen folders, to a temporary name first, then renames.
- An uncertain match becomes a question. A person's edit is never replaced.
- Unknown is an answer. Never guess that a game will run.

## Shared types

`formats::model` holds what crosses the border: `Field`, `MediaType`, `SourceLibrary`, `ExportGame`, `Rendered`. `formats::rules::Target` is one rule file. `crates/engine/src/catalog/schema.sql` is the first version of the catalog, `MIGRATIONS` in `mod.rs` holds the later steps, `search.sql` beside it is derived from the rest. Change these only together with every user of them.

System ids are the ES-DE names (`psx`, `snes`) with regional twins folded into one, listed in `data/systems.tsv`.

## Modules

`formats`

| Module | Job |
| --- | --- |
| `systems` | System ids, names, marks. Folder name to system and back per target, from `data/systems.tsv` and `data/folders/*.tsv` |
| `rules` | `Target`, `all()`, `get(id)` from `data/rules/*.toml` |
| `launchbox` | LaunchBox's platforms, image types, region folders, file names and XML elements, from `data/launchbox/`. `values` converts what a `<Game>` holds, and `document` changes its files and keeps the rest byte for byte |
| `names` | No-Intro, Redump, TOSEC and GoodTools file names |
| `descriptors` | M3U, CUE, GDI, CCD, MDS: references in, rewritten text out |
| `gamelist` | Tolerant `gamelist.xml` reader, writer and merge for all EmulationStation dialects and `miyoogamelist.xml`, with the file beside each list where Recalbox 10 keeps favorites and play counts |
| `hyperspin` | HyperSpin 1's `<menu>` lists: a reader that repairs a bare `&`, and a writer that keeps every byte it doesn't change |
| `retrofe` | The settings of RetroFE and its collections, which move games and artwork. Its lists are those of HyperSpin |
| `playlist` | RetroArch `.lpl`, also compressed, and Ludo `.csv` |
| `minui`, `muos`, `imgs` | Their small list formats |
| `pegasus` | Pegasus's metadata files: tolerant reader and merge |
| `steam_srm` | The list for Steam ROM Manager's Manual parser: titles, commands quoted for the computer with Steam |
| `attract` | Attract-Mode's text files: lists with 15 to 24 columns, tags, emulator files and displays in its settings. Each merge keeps the lines it does not own byte for byte |
| `detect` | Which product a folder holds, from the signs in the rule files and `data/products.toml`. `choose` takes the first launcher that will do, for an import or an export, and names the others for the person |
| `read` | One reader per family: `es_de`, `emulationstation`, `handheld`, `minui`, `muos`, `launchbox`, `attract`, `hyperspin`, `retrofe`, `retroarch`, `openemu`, `lutris`, `pegasus`, `daijisho`, `folders`, and `skyscraper_cache`, which holds no game file: its entries carry the SHA-1 that finds a file of the vault, and the site and time of each value. Each is `fn read(&Found)`, chosen by `read::read`. The last step for a library in SQLite is `database::read_tables`, with the rows that the engine read |
| `write` | `fn render(target, root_on_device, launch_command, games, destination) -> Rendered`, chosen by `Target::writer`. `game_lists` renders the person's lists as the launcher's collections, one file each, and switches them on in ES-DE's settings. `place` and `media_place` fill the paths of a rule file. `settle_titles` gives games titles of their own where the target tells them apart by title, keeping those its list has, before the pictures get their names. `settle_folders` says which console folder and which file the target has for a game already, for a target that names both in its lists (LaunchBox). `start_of` finds the file that starts a game which is a whole folder |
| `bios`, `players`, `arcade` | Lookups: which system files an emulator needs, which file types it opens, which files an arcade set needs |
| `paths` | Paths as text with `/`, as lists and the catalog hold them |
| `dat` | Logiqx XML, MAME and clrmamepro DAT files, for arcade sets and the game database, and support files such as `catver.ini`. A DAT that declares entities is refused |

`engine`

| Module | Job |
| --- | --- |
| `vault` | Create, open, lock, move, folder tree. Background work takes its own `Vault::handle` |
| `catalog` | All SQL on the vault: `releases`, `matches` (with the game database), `files`, `system`, `sources`, `edits`, `tags`, `search`, `game_lists` (lists by hand and by rule, and the collections of sources offered as lists), `destinations` (the destinations that the person asked to remember: drive, place, apps, and the games as rules of consoles, tags, lists, favourites and single games), `online` (the queue of each site online, and what it didn't find), `questions`, `alternatives` (the pictures and values beside the ones in use, to choose or remove), `undo` (the last change, every such removal until the app closes, and what the last import changed), `operations`, `manage` (remove, change system), `compare` (with a backup). Wrap several writes in `Catalog::batch` |
| `media` | Thumbnails in the rebuildable `cache/artwork`, and pictures and videos that the person adds |
| `backup`, `health`, `manage` | Snapshots, missing and changed files, remove and change system. `manage` moves the files, `catalog/manage` changes the rows |
| `scan`, `group`, `identify`, `hash` | Files of a source, then games, then system and fingerprints |
| `copy` | One file with a known hash into the vault: temporary name, compare, rename. The same bytes are stored once. The files of an import go through `import/stage` |
| `bin` | The computer's bin, for removed files and for changed ones that get their old content back |
| `saves` | Saved games backed up from a place (D-113): `files_in` finds them, `Names` links each to a game by the names of the games' files there, `back_up` copies what is new or changed since the place showed it last, and links a copy without a game once its game is there. `catalog/saves` keeps the copies, the newest of each save, the questions about a save changed at two places, and Undo of one backup. Nothing is written to a device |
| `reference` | The optional game database, with its own SQL: lookups, download and install, and `write` for its lists. `database_files` reads the lists, packs and support files that the person adds, each into a database of its own in the vault's `databases/` folder, so that each moves with the vault and can be removed alone. The catalog keeps their order, which decides the match, and between details that are equally good. A game is looked up once in every database there is, so removing one changes no game, and a match that a newer database would change waits for the person's yes. `database_details` fills empty details from the details that lists and support files give, by entry or set name, as one change that Undo takes back, and finds better values than the vault has, which Needs attention offers when the person asks. `best_details` decides which value is the best one, by the order of sources in `data/best-details.toml` and by how many independent databases agree. `versions` gives it the title and version of arcade sets and the version of other games, and asks about titles that differ from an arcade list's. They take no part in the choice of the best value |
| `arcade_list` | The person's own list of arcade sets, for import, export and BIOS archives |
| `online_sources` | Asking sites online: what each is sent and the person's answer, `keys` in the computer's key store, the waits and pace from the sites' answers, the queue, and each console's id at a site from `data/online-ids.tsv`. Answers and waits belong to the computer and stay in the settings folder, never in the vault |
| `lookup` | Find artwork and details: one lookup at a time, with the databases and `online_sources`. The catalog keeps in `lookups` what each site found for each game, the choices about it and its own Undo, until the next lookup, so that it goes on after the app was closed |
| `durable` | The order in which files and folder names reach the drive, so that a power cut loses nothing the catalog lists |
| `import` | `source` (read once, from `tree`, `arcade`, `pictures`, `saves`, `titles` and `tables`, which reads a launcher's SQLite database from a copy), `plan` with `selection` (systems, lists and single games as one choice, the sets a game needs, what the last import of the source left out, and every game and list of the source for the window, which searches and filters them itself), then `copy` with `layout` (places in the vault), `stage` (safe copies), `batch` (into the catalog) and `journal` (its number, to continue or give up). `again` and `known` find what the vault has already. `match_certainty` says how sure it is that a game with the same title but another file is one of the vault, and keeps "Not the same". Its `candidates` are what plan and `differences` use for accepted matches: the very same file brings all its details, another edition only its description. The copy brings all of them only for the same files that Check matches showed (`Choices::same_files`), so it never brings more than the summary said. `enrich` holds the rules for media and details of games in the vault (skip, fill gaps, add beside, overwrite, ask), the answers of Compare and the differences they settle, and counts what the rules bring for the plan (`Effects`). `undo` takes back the whole last import until the next one starts. `recognise` runs in the background |
| `system_files`, `locate` | BIOS files and settings, with `wanted` for what the emulators of a target ask for, and accepting a missing file |
| `export` | `plan`, from `place` (the card), `check` (whether a folder may be written to), `places` (which real folder each path belongs to), `consoles` (its folders), `gather` with `layout` and `media`, `assign` (paths), `states` (what is there) and `lists`. The plan gives each of the person's game lists a file with the games that will be there, and changes a launcher's settings to show them only after a yes of their own. `write` carries it out with `transfer`, `artwork` and `manifest` (the app's own files in one folder and the games that they are for, all of them together in `records`), and `journal` keeps its number, to continue or give up. `report` and `warnings` say what gets lost. `own` knows an exported card again. `destinations` remembers the destination of an export and knows it again only by the token that each export writes into the app's record. Its drive and place say which destination to offer when a copied, cloned or older card makes the app ask, and whether a card with that token is on the same drive or needs a question. A one-time export to a copy gives it a token of its own. `proposal` finds the folders that a launcher uses for its games, pictures and lists, for the window to show. `apps` plans several apps at one destination, each with the plan it would get alone: a later app shares the files of an earlier one, takes no name of another file, and the record says which apps need each file. `saves` backs up the saves of a remembered destination at the start of every update review, from the folders its rule files name, and leaves out `saves_unconfirmed` |
| `drive`, `file_names` | Drives: space, identity, links, and the names that one can hold. For imports and exports |
| `progress`, `error` | How work reports and stops, and the one error type |
| `testing` | Small vaults with invented games, only in tests |

`src`

| Place | Job |
| --- | --- |
| `lib/api.ts`, `lib/types.ts` | The border: every command and event. A method `listGames` is the command `list_games` |
| `lib/mock/` | An invented vault behind the same border, for tests and `npm run dev` in a browser. Never in a build |
| `lib/app.svelte.ts` | What the whole window shares: vault, place, ticked games, running copy, error |
| `lib/text.ts` | The texts of the window, one part per screen. The engine writes sentences as well: errors, and the details in reports |
| `app.css` | Colours, sizes and page layouts. `parts/` holds the shared components |
| `shell/`, `screens/<name>/` | The frame, and one folder per screen, shown by `App.svelte` |

## Conventions

- Tests sit beside the code and use `fixtures` with temporary folders. A test name says the behaviour: `a_cleared_title_stays_cleared`. Every quirk taken from a launcher has a test.
- Longer tests of `x.rs` are in `x/tests.rs`.
- Tests in `engine` take small vaults with invented games from `testing.rs`.
- `crates/engine/tests/journeys` goes from a source to a device and back through the public functions. Its expected files are written by hand from what the launchers' sources say.
- Comments explain why, or name the launcher quirk. No comment repeats the code.
- Library code returns errors, it never panics on input.
- `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm run check` and `npm test` pass before a merge.
