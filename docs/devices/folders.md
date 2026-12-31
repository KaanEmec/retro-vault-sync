<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Plain folders

[All supported devices](../devices.md)

## Beacon

Not tried. Runs on: Android. Rules taken from version: unknown. [Rule file](../../data/rules/beacon.toml).

### After the export

- In Beacon, add each console: its type, its player app and its folder, such as ROMs/psx.
- Get artwork in Beacon under Settings, Scraping.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
- Beacon asks ScreenScraper and SteamGridDB for artwork. Both need an account.
- Each emulator needs access to the console's own folder, such as ROMs/psx. Access to ROMs alone may not be enough.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how Beacon keeps collections.

### Not established

- Whether Beacon looks into subfolders.
- Whether it shows each disc of a game beside its playlist.
- Whether it finds artwork by file name.
- Which file types it shows.
- The format of its library and of its backups.

## Console Launcher

Not tried. Runs on: Android. Rules taken from version: 2.0.0-beta.8.9. [Rule file](../../data/rules/console-launcher.toml).

### After the export

- In Console Launcher, choose the folder ROMs. It makes a console out of each folder in it.
- Get artwork in Console Launcher.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
- Leave games where they are. Console Launcher forgets the settings of a game that moves.
- Console Launcher keeps your own pictures by file name, so they find a game with the same name again.
- Each emulator needs access to the console's own folder, such as ROMs/psx. Access to ROMs alone may not be enough.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how Console Launcher keeps collections.

### Not established

- Whether Console Launcher knows a console by the short name of its list or by other names too.
- Whether it looks into subfolders.
- Whether it shows each disc of a game beside its playlist.
- Where it saves playlists that it writes itself.
- Whether it reads a gamelist.xml.

## Lemuroid

Not tried. Runs on: Android. Rules taken from version: 1.17.0. [Rule file](../../data/rules/lemuroid.toml).

### After the export

- In Lemuroid, choose the folder ROMs.
- Wait until Lemuroid has read the games. It looks for covers by itself.

### Games not showing up?

- Lemuroid takes titles and covers from its own database. It shows a game that it doesn't know under its file name, without a cover.
- Leave the console folders as they are. Lemuroid needs their names for discs and arcade games.
- A game whose discs lie in folders of their own doesn't show up. Lemuroid takes a playlist only with bare file names.
- Lemuroid opens .zip files, but no .7z files.
- A file of another type shows up only when Lemuroid's database knows its content.
- Choose the folder ROMs itself. Lemuroid also finds the BIOS files in it.

### Game lists

Lemuroid has no collections that a file could hold.

### Not established

- Whether Lemuroid starts Neo Geo games, which need a BIOS set beside them. It has no console folder for them here.
- Whether Lemuroid takes the folder ROMs again by itself after the card was exchanged.

## NeoStation

Not tried. Runs on: Android, Windows, Linux, macOS. Rules taken from version: 1.0.0-rc.2. [Rule file](../../data/rules/neostation.toml).

### After the export

- In NeoStation, add the folder ROMs to its ROM folders.
- Get artwork in NeoStation. It asks ScreenScraper for it.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
- NeoStation knows a console by the name of its folder, so leave the folders as they are.
- Organize Multi-Disc Games moves files. After it, the next export may copy moved games again.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how NeoStation keeps collections.

### Not established

- Whether NeoStation reads a gamelist.xml or artwork that is there already.
- Whether ScreenScraper is asked by content or by file name.
- Whether upper and lower case matter in the names of the console folders.
- Where NeoStation keeps saves.

## OpenEmu

Not tried. Runs on: macOS. Rules taken from version: 2.4.1. [Rule file](../../data/rules/openemu.toml).

### After the export

- Drag the folders bios and roms into OpenEmu's window.

### Games not showing up?

- OpenEmu needs its BIOS files before it takes the games of some consoles.
- When OpenEmu asks for the console of a .bin file that lies beside a .cue file, skip it. It belongs to that disc.
- OpenEmu puts all files of a game with several discs into one folder. It refuses the game when files of two discs have the same name.
- OpenEmu names a new game after its file. Titles and other details stay in the vault.

### Game lists

OpenEmu keeps its collections in its own database, which the app never writes.

### Not established

- Whether OpenEmu asks about every .bin file that belongs to a disc when a whole folder is dragged in.

## Plain folders

Not tried. Runs on: Windows, macOS, Linux, Android, a device's card or drive. Rules taken from version: 1. [Rule file](../../data/rules/folders.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.

### Game lists

A plain folder has no lists.

## RESET Collection

Not tried. Runs on: Android. Rules taken from version: 2.0. [Rule file](../../data/rules/reset-collection.toml).

### After the export

- In RESET Collection, add each console and choose its folder, such as ROMs/psx.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
- Pictures missing? Delete the file .nomedia in Pictures/reset_collection, then restart the device. The gallery shows the pictures then too.
- Each emulator needs access to the console's own folder, such as ROMs/psx. Access to ROMs alone may not be enough.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how RESET Collection keeps lists of games.

### Not established

- Whether RESET Collection looks into subfolders.
- Whether it shows each disc of a game beside its playlist.
- Whether it finds artwork by itself.
- Which file types it shows.
- The format of its library and of its backups.

## RetroFrame

Not tried. Runs on: Android. Rules taken from version: 0.22.0. [Rule file](../../data/rules/retroframe.toml).

### After the export

- In RetroFrame, add your game folders, such as ROMs/psx.
- Choose an emulator for each console. RetroFrame gets covers by itself.

### Games not showing up?

- A game is named after its file. Titles and other details stay in the vault.
- RetroFrame gets covers and details from the servers of the libretro project.
- RetroFrame needs Android 11 or later.
- Each emulator needs access to the console's own folder, such as ROMs/psx. Access to ROMs alone may not be enough.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how RetroFrame keeps collections.

### Not established

- Whether to add the folder ROMs or each console folder.
- Whether RetroFrame knows a console by the name of its folder.
- Whether it looks into subfolders.
- Whether it shows each disc of a game beside its playlist.
- Which file types it shows.
- Whether it finds covers by file name or by content.

## RGLauncher (Anbernic)

Not tried. Runs on: Android. Rules taken from version: unknown. [Rule file](../../data/rules/rglauncher.toml).

### After the export

- In RGLauncher, open a console, press Select and choose ROM Setting. Remove the path that is there, and add the console's folder with the plus sign, such as ROMs/psx.
- Choose Start searching for games. Do the same for each console.

### Games not showing up?

- This export was not tested on a device. What it says about RGLauncher comes from a guide by a user.
- Without a game list, RGLauncher shows file names, as its users report. Titles and other details stay in the vault.
- RGLauncher finds new games with Select, Tools, Scan rom on TF card.
- For pictures, the guide uses the program Skraper with its option Recalbox, which writes a game list and pictures into each console folder. It says that the console folders must then lie in the card's root, not in ROMs.
- A launcher such as ES-DE shows your titles and artwork on the same device. Export for ES-DE on Android to use it.
- Each emulator needs access to the console's own folder, such as ROMs/psx. Access to ROMs alone may not be enough.
- This export has no BIOS files. Each emulator looks in a folder of its own.

### Game lists

No source says how RGLauncher keeps collections.

### Not established

- Whether RGLauncher looks into subfolders.
- What RGLauncher reads of the game list that Skraper writes. The guide shows only pictures, and a comment below it says that titles come from the list too.
- Whether it shows each disc of a game beside its playlist.
- Which file types it shows.
