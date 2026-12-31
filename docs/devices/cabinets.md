<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Launchers for arcade cabinets

[All supported devices](../devices.md)

## HyperSpin 1

Not tried. Runs on: Windows. Rules taken from version: 1. [Rule file](../../data/rules/hyperspin.toml).

### After the export

- In HyperHQ, add each new console to the main menu under the name of its folder in Roms.
- Give each new console its emulator and its folder in Roms, in HyperHQ or RocketLauncher.

### Games not showing up?

- HyperSpin shows only the games in Databases, under the name of the console in the main menu.
- Artwork1 holds the box, Artwork2 the disc or cartridge, Artwork3 the screenshot and Artwork4 the title screen. The theme decides which of them it shows.

### Not established

- HyperSpin 1 is closed source, so its rules come from programs that work with it and from its forum.
- The names of about ninety consoles that RocketLauncher doesn't know. Give the console in HyperHQ the name of its folder.

## HyperSpin 2

Not tried. Runs on: Windows, Linux. Rules taken from version: 2.0.336. [Rule file](../../data/rules/hyperspin-2.toml).

### After the export

- In HyperHQ, open Settings > Library > Auto Import, pick the folder Roms and look over the consoles it found.
- Refresh the games of consoles that HyperHQ already has.
- Refresh the media of each console, so that HyperHQ takes the new pictures.

### Games not showing up?

- HyperHQ names the games itself. It takes no titles or other details from files, so those stay in the vault.
- A console with another name in HyperHQ needs its folder in Media under that name.
- Leave Search Subfolders off. The folders in Roms hold the discs of games with a playlist.

### Not established

- Which folder names Auto Import recognises. The names are those that HyperSpin 1 and RocketLauncher use.
- Which picture types HyperSpin 2 reads besides PNG.
