# Retro Vault Sync

Curate once. Deploy anywhere.

A desktop app for people who collect retro games. It copies your existing game libraries into one portable vault, keeps every game, picture and edit there, and writes ready-to-use libraries for the device or frontend you choose.

**State:** 1.5 is the first release, for Windows. No target has been tried on a real device yet, and the app hasn't been built for macOS or Linux at this version. Don't trust it with the only copy of anything.

## What it does

- **Import.** It reads libraries from EmulationStation based systems such as ES-DE, EmuDeck and Batocera, from many handheld firmwares, from LaunchBox, HyperSpin 1 and RetroFE, from the playlists of RetroArch, Lakka and Ludo, and from plain folders. A playlist made on another computer needs one answer about where its games are now. You take everything in two steps, or choose systems and games, or bring only media and details for games you have; nothing is copied before you start. Your folder layout stays as it is. Uncertain matches become questions for you.
- **Keep.** The vault is one folder with your games, artwork and system files, and one database with your details and edits. Move the folder and everything moves with it.
- **Export.** It writes the folders, game lists and pictures a target expects, and shows what that target can't keep. The vault keeps it all for the next export.

[Supported devices and frontends](docs/devices.md) lists every export target, with the steps left for you on the device.

## What it leaves alone

- The libraries you import from are only read.
- An export writes only inside the folder or card you choose. It reports conflicts before it overwrites anything.
- Saved games are copied into the vault by imports and updates. Nothing is ever written back: an export never changes or deletes the saves on a device.
- Where a target has no place for a picture or a detail, the vault still keeps it.
- The app comes with no games, BIOS files or artwork, and it installs no emulator.

## Install

[Install](docs/install.md) lists the files of a release, and says how to open the app when your system warns at the first start, because the app is not signed yet.

## Build from source

You need:

- a current stable [Rust](https://rustup.rs)
- [Node](https://nodejs.org) 24 or newer
- the [system packages of Tauri 2](https://v2.tauri.app/start/prerequisites/) for your system

Then, in the folder of this file:

```sh
npm ci
npm run tauri dev     # the app
npm run tauri build   # an app for your own system, below target/release
```

To work on the window alone, `npm run dev` shows it with invented games at http://127.0.0.1:1420.

## Get help

Ask in the [issues on GitHub](https://github.com/KaanEmec/retro-vault-sync/issues). These places in the app help too:

- An import and an export each keep a report. It says what was left out and why, and Activity shows it again later.
- Needs attention lists missing files, unsure matches and pictures without a game. It answers what it can tell by itself, and one answer can go to many lines at once.
- [Supported devices and frontends](docs/devices.md) has the steps for each device.

## Contribute

- [ARCHITECTURE.md](ARCHITECTURE.md) says where code belongs, and [How a game travels](docs/how-a-game-travels.md) follows one through it.
- [data/README.md](data/README.md) explains how to add a target. Often it needs no code.
- Before a change is merged, these must pass:

```sh
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace && npm run check && npm test
```

- After a change to the catalog, import or export, `cargo run --release -p speed` measures an invented vault of 100,000 games. It takes three to six minutes.

## Credits and licences

The app is licensed under [GPL-3.0](LICENSE).

The tables in `data/` hold facts such as folder names, file types and file hashes, taken from the work of many projects: ES-DE, libretro, Batocera, the handheld firmwares and others. [data/SOURCES.md](data/SOURCES.md) names each source with its version and licence. Some keep their own terms, for example the hashes from the libretro database (CC BY-SA 4.0).

The optional game database is not part of this repository. It is built from MAME software lists, No-Intro, Redump and Retool clone lists. Their terms are in [data/gamedb/sources.tsv](data/gamedb/sources.tsv), and the Retool notice in [data/gamedb/retool-LICENSE.txt](data/gamedb/retool-LICENSE.txt).

Names of products and consoles belong to their owners. This project is not connected to any of them.
