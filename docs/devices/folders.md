<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Plain folders

[All supported devices](../devices.md)

## OpenEmu

Not tried. Runs on: macOS. Rules taken from version: 2.4.1. [Rule file](../../data/rules/openemu.toml).

### After the export

- Drag the folders bios and roms into OpenEmu's window.

### Games not showing up?

- OpenEmu needs its BIOS files before it takes the games of some consoles.
- When OpenEmu asks for the console of a .bin file that lies beside a .cue file, skip it. It belongs to that disc.
- OpenEmu puts all files of a game with several discs into one folder. It refuses the game when files of two discs have the same name.
- OpenEmu names a new game after its file. Titles and other details stay in the vault.

### Not established

- Whether OpenEmu asks about every .bin file that belongs to a disc when a whole folder is dragged in.

## Plain folders

Not tried. Runs on: Windows, macOS, Linux, Android, a device's card or drive. Rules taken from version: 1. [Rule file](../../data/rules/folders.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
