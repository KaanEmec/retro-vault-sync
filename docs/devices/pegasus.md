<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Pegasus

[All supported devices](../devices.md)

## Pegasus

Not tried. Runs on: Windows, macOS, Linux. Rules taken from version: alpha16-113. [Rule file](../../data/rules/pegasus.toml).

### Before you export

- The export can't know which program starts your games. They show up in Pegasus, but start only where their collection has a launch line. Add it to the metadata.pegasus.txt of each console, unless a metadata.txt beside it has one. Lines that are there stay.

### After the export

- If Pegasus doesn't show the new consoles, add each folder in roms to its game directories in the settings.
- Start Pegasus again, or reload the games in its menu.

### After new titles

- Games start with the launch line of their collection, in metadata.pegasus.txt or in a metadata.txt beside it. Where neither has one, write it below the collection line of metadata.pegasus.txt.

### Games not showing up?

- An example of a launch line: launch: retroarch -L snes9x_libretro "{file.path}"
- Pegasus looks for metadata.pegasus.txt only in the folders in its settings, not in the folders below them.
- Pegasus shows only the highest number of players, and the first of January for a year alone. The file has what the vault has.
- If a metadata.txt lies beside our file and has one collection, the games join it and use its launch line.
- Favourites are set in Pegasus itself, so the export leaves them out.
- Pegasus has no BIOS folder. Each emulator looks in its own.

### Game lists

The app doesn't write your game lists as collections of Pegasus yet.

### Not established

- Which file wins when metadata.txt and metadata.pegasus.txt name the same game. The report names these games.
- Which details win when Pegasus also reads a gamelist.xml for the same games.

## Pegasus on Android

Not tried. Runs on: Android. Rules taken from version: alpha16-113. [Rule file](../../data/rules/pegasus-android.toml).

### Before you export

- Close Pegasus on the device.
- The export can't know which program starts your games. They show up in Pegasus, but start only where their collection has a launch line. Add it to the metadata.pegasus.txt of each console, unless a metadata.txt beside it has one. Lines that are there stay.

### After the export

- If Pegasus doesn't show the new consoles, add each folder in roms to its game directories in the settings.
- Start Pegasus again, or reload the games in its menu.

### After new titles

- Games start with the launch line of their collection, in metadata.pegasus.txt or in a metadata.txt beside it. Where neither has one, write it below the collection line of metadata.pegasus.txt.

### Games not showing up?

- Pegasus looks for metadata.pegasus.txt only in the folders in its settings, not in the folders below them.
- Pegasus shows only the highest number of players, and the first of January for a year alone. The file has what the vault has.
- An example of a launch line, for PPSSPP: launch: am start --user 0 -a android.intent.action.VIEW -n org.ppsspp.ppsspp/.PpssppActivity -d {file.path}
- With Android 10 or later it often needs {file.documenturi} instead of a path.
- Favourites are set in Pegasus itself, so the export leaves them out.
- Covers can also appear in the gallery of the phone. An empty file .nomedia in the media folder of a console keeps them out.
- DuoLauncher reads these files too. It looks for the games by itself, up to three folders below roms, and needs no launch line.

### Game lists

The app doesn't write your game lists as collections of Pegasus yet.

### Not established

- Which file wins when metadata.txt and metadata.pegasus.txt name the same game. The report names these games.
- Which details win when Pegasus also reads a gamelist.xml for the same games.
