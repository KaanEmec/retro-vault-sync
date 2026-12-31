# How a game travels

This page follows one game from a card into the vault, and from there to a device. The [architecture](../ARCHITECTURE.md) lists every module. All paths here are below `crates/engine/src`, unless they start with `formats`.

## Into the vault

| Step | Function | Takes | Gives |
| --- | --- | --- | --- |
| 1. What is this folder? | `formats::detect::detect` | A folder | Every `Found` product, with its version and the signs that say so |
| 2. Read its lists | `formats::read::read` | `Found` | `SourceLibrary`: consoles, entries, collections, notes |
| 3. Read its files | `import::Source::read` | `Request` and the `Lists` to look things up in | `Source`: games with their parts, artwork, BIOS files, saves |
| 4. Compare | `import::compare` | `Source`, vault | `Compared`: what the vault has already, judged by size and samples |
| 5. Review | `import::plan` | `Source`, `Choices`, `Goal` | `ImportPlan` for the window. Nothing is copied |
| 6. Start | `import::begin` | `Source`, `Choices` | The number of the operation |
| 7. Copy | `import::run` | The same and the number | `Report` |
| 8. Recognise | `import::recognise` | Vault, game database | Hashes, better titles, questions |

Step 3 uses `scan` for the files, `group` to join discs and tracks into games, and `identify` for the console. Steps 4 and 5 run again whenever the person changes a choice, without reading the source again.

Step 7 takes one game at a time:

1. `import/known.rs` looks for the same bytes in the vault. Such a file is not stored again.
2. `import/stage.rs` copies every other file to `cache/import-<number>`, reads the copy back and compares it.
3. `import/batch.rs` waits for 32 games or 256 MB. Then the copies get their names, and the catalog lists them in one transaction, together with the steps that are done.

So after a crash the vault holds whole games only, and `run` with the same number goes on with the rest.

### Two ways to copy into the vault

- `import/stage.rs` is for many files whose hashes are not known yet: the games and artwork of an import.
- `copy.rs` is for one file whose hash was read before: BIOS files, settings, a missing file that the person found, and artwork that the person adds.

Both use a temporary name, a comparison and a rename. Both put a changed file into the bin before they replace it. `durable.rs` holds the order in which things must reach the drive.

## To a device

| Step | Function | Takes | Gives |
| --- | --- | --- | --- |
| 1. Look at the destination | `export::place::look` | Vault, `Request`, `Target` | `Look`: the real folders with their drives and space, launcher version, notices, blockers |
| 2. Collect the games | `export/gather.rs` | Catalog, `Request` | A `Draft` for each game: names, folder, chosen artwork, what gets lost |
| 3. Give every file a path | `export/assign.rs`, `export/consoles.rs` | Drafts, the console folders of the card | `PlannedFile`s that the drives can hold and that don't clash |
| 4. Compare with the card | `export/states.rs` | Planned files, `Records` | A `State` for each: new, updated, identical, conflicting or excluded |
| 5. Write the lists in memory | `export/lists.rs`, `formats::write::render` | Games as `ExportGame`, the lists that are there | `Rendered`: lists that keep what the launcher added |
| 6. Review | `export::plan::plan` | Steps 1 to 5 together | `Plan`. Nothing is written |
| 7. Start | `export::journal::begin` | `Plan` | The number of the operation |
| 8. Copy | `export::write::run` | The same and the number | `Report` |

Step 8 sends games and BIOS files first, then artwork, and lists last. A list names only what arrived. `export/transfer.rs` copies each file: a line in the manifest, a temporary name, a comparison, a rename. This is a third way to copy, because a card has no catalog. Its manifest in `.retro-vault-sync` says which files are the app's own, for which games of which vault it wrote them, and which apps at the destination need them. Without a question the app replaces or removes only its own files for the same game and app, and removes one only once no app there needs it. An app's need goes into the manifest before its run writes anything, and a line from before v1.5 counts for every app. Several apps at one destination are planned together in `export/apps.rs`, and share each file that they would write alike. A file of someone else or of another game is a conflict: it stays, unless the person said yes to replacing this very file, and a yes counts once. After that the file belongs to the new game. `transfer.rs` looks again right before it writes. It makes a new folder only while the drive is the one of the plan. Three kinds still go, because the device would show them instead of what is new: menu caches, which the report names, edits that the launcher left beside a list, and pictures that spruceOS made, which the preview names. All but the caches are kept in `.retro-vault-sync/kept`, together with the old lists. There `original` holds the first copy of every file for good, and the last five exports have a folder each.

Some launchers keep their games, pictures or lists apart, perhaps on another drive. `export::propose` reads where from the launcher's settings, the person can change it, and `Request::folders` holds what was chosen. Which parts a launcher can have apart follows from its rule file: `export/places.rs` offers pictures and lists that don't lie with the games. Every planned path stays the usual one, such as `ES-DE/gamelists/psx/gamelist.xml`. Only `Places` turns it into the real place, and proves that no link leads out of that folder. Settings can also put a part into the usual folder of another one that lies apart. That part stays at the export root, where the window shows it. Each folder is checked on its own and has its own `.retro-vault-sync`, so two cards can share one folder of pictures. An export stops before the first change when one of its folders is away.

No export writes to a library that was imported. The catalog knows where its games, pictures and lists were read, and `export/check.rs` refuses those folders. Copies that the app made itself don't count. The records in the folders above a file tell them apart.

`export::write::resume` plans again, finds what arrived, and sends the rest.

## Names that come up more than once

| Name | Meaning |
| --- | --- |
| `Request` | What the person asked for: what to import, or what to send where. It is stored, so that work can continue. |
| `Source` | In `import`, a library that was read. In `export`, where the bytes of a file come from. In `catalog`, a library that was imported before. |
| `Found` | What a search came up with: a product in `detect`, BIOS files and settings in `system_files`. |
| `Part` | One file of a game, such as a disc or a track. In `export::place`, a part of the target. |
| `Match` | The entry of a list that fits a file: of the game database in `reference`, of an arcade list in `formats::arcade`, or of a missing file in `locate`. |
| `Evidence` | What a match in the game database rests on: a hash, a serial or only a name. |
| `Reason` | Why a file is left out, at an import or at an export. |
| `Notice`, `Blocker` | Something to know before an export, and something that must change before it can start. |
| `Plan` | Everything that will happen, for the review. |
| `Report` | What happened. It is stored with the operation and shown in Activity. |
