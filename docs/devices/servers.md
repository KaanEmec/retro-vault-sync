<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Servers

[All supported devices](../devices.md)

## RomM

Not tried. Runs on: a server. Rules taken from version: 5.5.2. [Rule file](../../data/rules/romm.toml).

### Before you export

- Choose the library folder of the server, the one that holds `roms`. Docker knows it as `/romm/library`.
- The export reads `config.yml` in that folder, or in a folder `config` in it or beside it. If yours is elsewhere, check that it sets no other folder structure.

### After the export

- In RomM's `config.yml`, put `gamelist` first in `scan.priority.metadata` and in `scan.priority.artwork`. Otherwise the titles and pictures of online sources win over yours.
- In RomM, open Scan and choose the gamelist source. Run Quick scan for new games, Unmatched games for those that RomM had before your first export, and Update metadata after later exports.

### Games not showing up?

- A list in `config.yml` replaces RomM's own, so name the other sources after `gamelist` if you still want them.
- RomM shows covers, screenshots and manuals. For the other pictures and videos, add their kinds to `scan.media` in `config.yml`.
- RomM keeps the description and the manual that a game already has. A Complete rescan takes yours, but it also drops the game's other matches.
- Play counts, favorites and your own ratings belong to a user of the server. They can't be sent as files.
- System files aren't copied. Upload them in RomM, or put them into `bios` in a folder named like the console's.
- An arcade game with a disk image appears twice, because RomM takes the folder with the image for a game too.

### Game lists

RomM keeps its collections in its own database, and the export only writes files.

### Not established

- Whether a running server shows everything that this export writes.
