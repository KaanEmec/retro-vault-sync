<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Pegasus

[All supported devices](../devices.md)

## Pegasus

Not tried. Runs on: Windows, macOS, Linux. Rules taken from version: alpha16-113. [Rule file](../../data/rules/pegasus.toml).

### After the export

- If Pegasus doesn't show the new consoles, add each folder in roms to its game directories in the settings.
- Start Pegasus again, or reload the games in its menu.
- To start games, write a launch line below the collection line in each metadata.pegasus.txt. The next export keeps it.

### Games not showing up?

- Pegasus looks for metadata.pegasus.txt only in the folders in its settings, not in the folders below them.
- Pegasus shows only the highest number of players, and the first of January for a year alone. The file has what the vault has.
- If a metadata.txt lies beside our file and has one collection, the games join it and use its launch line.
- Pegasus has no BIOS folder. Each emulator looks in its own.

### Not established

- Which file wins when metadata.txt and metadata.pegasus.txt name the same game. The report names these games.
- Which details win when Pegasus also reads a gamelist.xml for the same games.

## Pegasus on Android

Not tried. Runs on: Android. Rules taken from version: alpha16-113. [Rule file](../../data/rules/pegasus-android.toml).

### Before you export

- Close Pegasus on the device.

### After the export

- If Pegasus doesn't show the new consoles, add each folder in roms to its game directories in the settings.
- Start Pegasus again, or reload the games in its menu.
- To start games, write a launch line below the collection line in each metadata.pegasus.txt. The next export keeps it.

### Games not showing up?

- Pegasus looks for metadata.pegasus.txt only in the folders in its settings, not in the folders below them.
- Pegasus shows only the highest number of players, and the first of January for a year alone. The file has what the vault has.
- A launch line on Android is an am start command. With Android 10 or later it often needs {file.documenturi} instead of a path.
- Covers can also appear in the gallery of the phone. An empty file .nomedia in the media folder of a console keeps them out.
- DuoLauncher reads these files too. It looks for the games by itself, up to three folders below a folder Roms, and needs no launch line.

### Not established

- Whether DuoLauncher, which looks for a folder `Roms`, also finds `roms`.
- Which file wins when metadata.txt and metadata.pegasus.txt name the same game. The report names these games.
- Which details win when Pegasus also reads a gamelist.xml for the same games.
