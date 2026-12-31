<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# EmulationStation frontends on computers and phones

[All supported devices](../devices.md)

## Daijisho

Not tried. Runs on: Android. Rules taken from version: 1.5.0. [Rule file](../../data/rules/daijisho.toml).

### Before you export

- Daijisho takes titles and pictures only by hand, console by console, and again after you add games. ES-DE on Android shows more of your library without that, so it is the easier choice.
- Daijisho and ES-DE can share one ROMs folder, but not games on several discs. For those, use a separate card or folder for each of the two.

### After the export

- In Daijisho, open Settings, Library and turn on Do not scrape preview media. Then add each console with its folder in ROMs, and sync.
- Edit each console. Use Import Preview Media for its box-art, screenshots and titles folders in Daijisho-import, then Import Skraper UI generated gamelist.xml file or dat file. Sync again.
- Whenever you add games, sync Daijisho again and repeat the second step. Full help: https://github.com/TapiocaFox/Daijishou/wiki/How-to-Use-Daijish%C5%8D#import-scraped-media

### Games not showing up?

- Each console has its own folder for the import, such as Daijisho-import/psx.
- If the import from a memory card fails, copy Daijisho-import to the internal storage and choose it there.
- Without Do not scrape preview media, Daijisho can replace the imported pictures with its own.
- Daijisho doesn't list the .bin file of a PlayStation game. It starts the game from its .cue, .chd, .m3u or .pbp file.
- Merge playable items puts discs, regions and versions with similar titles into one entry. Turn it off if a game is missing.
- Daijisho has no folder for system files. Each emulator looks in its own.

### Game lists

No source says how Daijishō takes collections from a file.

### Not established

- Whether Daijisho matches the list by the whole path or by the file name alone. Games in subfolders may stay without their titles.
- Whether it keeps more of the list than path, title, description and genre. That it keeps the genre is known only from its users.
- Whether the discs beside a playlist are listed as games of their own.
- Whether a .nomedia file would hide the pictures from the import. The export writes none, so the phone's gallery can show them.

## EmuDeck on Linux and Steam Deck

Not tried. Runs on: Linux. Rules taken from version: 2.7. [Rule file](../../data/rules/emudeck.toml).

### Before you export

- Run this app on the Steam Deck itself. EmuDeck keeps its game lists in the home folder, even when the games are on a card.

### After the export

- Start ES-DE again.

### Games not showing up?

- The memory card and the home folder can both have an Emulation folder. EmuDeck uses only one of them.
- ES-DE reads its lists only when it starts.

### Game lists

ES-DE keeps its collections in its own folder in the home folder, and the Emulation folder has no link to it. Export to ES-DE to send game lists.

### Not established

- Which emulators keep real files in Emulation/saves and which only a link.

## EmuDeck on Windows

Not tried. Runs on: Windows. Rules taken from version: 2.7. [Rule file](../../data/rules/emudeck-windows.toml).

### After the export

- Start ES-DE again.

### Games not showing up?

- Two drives can both have an Emulation folder. EmuDeck uses only one of them.
- ES-DE reads its lists only when it starts.

### Game lists

ES-DE keeps its collections in its own folder, and the Emulation folder has no link to it. Export to ES-DE to send game lists.

### Not established

- Which emulators keep real files in Emulation/saves and which only a link.

## ES-DE on Android

Not tried. Runs on: Android. Rules taken from version: 3.4.0 to 3.5.0. [Rule file](../../data/rules/es-de-android.toml).

### Before you export

- Close ES-DE on the device.

### After the export

- In ES-DE, choose the ROMs and ES-DE folders if it asks for them.
- Give each emulator access to its own console folder, such as ROMs/psx.
- Start ES-DE again.

### Games not showing up?

- An emulator needs access to the console's own folder. Access to ROMs alone isn't enough.
- Keep the console folders in lower case. Some emulators don't start games otherwise.
- ES-DE reads its lists only when it starts.
- ES-DE has no BIOS folder. Each emulator looks in its own.
- Cocoon shows these games too: choose the ES-DE folder in Settings, Library & Data, ES-DE Integration.
- Nori shows them too: choose the whole ES-DE folder as its metadata folder.
- iiSU can use the artwork: link the ES-DE folder. Its titles may still be file names.
- DuoLauncher looks for the games by itself and reads these lists and artwork. It needs Android 11 or later.
- A new game list shows only once it is switched on in ES-DE's game collection settings.

### Game lists

Each one goes to `ES-DE/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Whether iiSU reads titles from the lists of ES-DE.
- Whether DuoLauncher, which looks for a folder `Roms`, also finds `ROMs`.
- Whether Cocoon takes every console folder. It has its own names for a few consoles.
- Where saves are. Each emulator uses its own folder.
- Whether the artwork may lie on another drive than the games.

## ES-DE on Linux

Not tried. Runs on: Linux. Rules taken from version: 3.4.0 to 3.5.0. [Rule file](../../data/rules/es-de-linux.toml).

### After the export

- Start ES-DE again.

### Games not showing up?

- ES-DE reads its lists only when it starts.
- If ES-DE uses another games or artwork folder than the usual one, choose that folder before the export.
- ES-DE has no BIOS folder. Each emulator looks in its own.
- A new game list shows only once it is switched on in ES-DE's game collection settings.

### Game lists

Each one goes to `ES-DE/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Where saves are. Each emulator uses its own folder.

## ES-DE on macOS

Not tried. Runs on: macOS. Rules taken from version: 3.4.0 to 3.5.0. [Rule file](../../data/rules/es-de-macos.toml).

### After the export

- Start ES-DE again.

### Games not showing up?

- ES-DE reads its lists only when it starts.
- If ES-DE uses another games or artwork folder than the usual one, choose that folder before the export.
- ES-DE has no BIOS folder. Each emulator looks in its own.
- A new game list shows only once it is switched on in ES-DE's game collection settings.

### Game lists

Each one goes to `ES-DE/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Where saves are. Each emulator uses its own folder.

## ES-DE on Windows

Not tried. Runs on: Windows. Rules taken from version: 3.4.0 to 3.5.0. [Rule file](../../data/rules/es-de-windows.toml).

### After the export

- Start ES-DE again.

### Games not showing up?

- ES-DE reads its lists only when it starts.
- If ES-DE uses another games or artwork folder than the usual one, choose that folder before the export.
- ES-DE has no BIOS folder. Each emulator looks in its own.
- A new game list shows only once it is switched on in ES-DE's game collection settings.

### Game lists

Each one goes to `ES-DE/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Where saves are. Each emulator uses its own folder.

## RetroBat

Not tried. Runs on: Windows. Rules taken from version: 8.4.1. [Rule file](../../data/rules/retrobat.toml).

### After the export

- Start RetroBat again.

### Games not showing up?

- If RetroBat was open during the export, choose Update gamelists in its game settings.
- RetroBat before 8.4.1 calls the folder gameandwatch gw. Rename the folder there.

### Game lists

Each one goes to `emulationstation/.emulationstation/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Whether a new game list shows before it is switched on in the game collection settings.

## RetroDECK

Not tried. Runs on: Linux. Rules taken from version: 0.10.10b. [Rule file](../../data/rules/retrodeck.toml).

### After the export

- Start RetroDECK again.

### Games not showing up?

- RetroDECK can keep its games on a card and its lists in the home folder. Choose the folder of each part before the export, or games on the card get no titles and artwork.
- RetroDECK reads its lists only when it starts.
- A new game list shows only once it is switched on in ES-DE's game collection settings.

### Game lists

Each one goes to `retrodeck/ES-DE/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- How the built-in console list differs from the one of ES-DE 3.5.0.
