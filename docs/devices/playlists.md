<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Players with playlists

[All supported devices](../devices.md)

## Lakka

Not tried. Runs on: a device's card or drive. Rules taken from version: 6.1. [Rule file](../../data/rules/lakka.toml).

### Before you export

- Turn the device off before you take its card or drive out.

### After the export

- Restart Lakka.
- Choose a core when you start a game for the first time.

### Games not showing up?

- Lakka reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- Windows and macOS can't read Lakka's drive. Never format it.

### Game lists

Each one goes to `playlists/{list}.lpl`, with the games that are there.

## Ludo

Not tried. Runs on: Linux. Rules taken from version: 0.22.5. [Rule file](../../data/rules/ludo.toml).

### After the export

- Start Ludo again.

### Games not showing up?

- Ludo shows only consoles it has a core for.
- Ludo reads its lists when it starts.

### Game lists

No source says whether Ludo shows a list that isn't named after a console.

## RetroArch from Flathub on Linux

Not tried. Runs on: Linux. Rules taken from version: 1.22.2. [Rule file](../../data/rules/retroarch-flatpak.toml).

### After the export

- Start RetroArch again.
- Choose a core when you start a game for the first time.

### Games not showing up?

- RetroArch reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- A game with several discs is in the list once. Its core has to support playlists.

### Game lists

Each one goes to `.var/app/org.libretro.RetroArch/config/retroarch/playlists/{list}.lpl`, with the games that are there.

## RetroArch on Android

Not tried. Runs on: Android. Rules taken from version: 1.22.2. [Rule file](../../data/rules/retroarch-android.toml).

### Before you export

- Close RetroArch on the device.
- RetroArch looks for playlists and pictures in RetroArch on the device's own storage. If you export to a memory card, set the Playlists and Thumbnails folders in RetroArch's Directory settings to the card's RetroArch folder.

### After the export

- Start RetroArch again.
- Choose a core when you start a game for the first time.

### Games not showing up?

- RetroArch reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- A game with several discs is in the list once. Its core has to support playlists.

### Game lists

Each one goes to `RetroArch/playlists/{list}.lpl`, with the games that are there.

## RetroArch on Linux

Not tried. Runs on: Linux. Rules taken from version: 1.22.2. [Rule file](../../data/rules/retroarch-linux.toml).

### After the export

- Start RetroArch again.
- Choose a core when you start a game for the first time.

### Games not showing up?

- RetroArch reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- A game with several discs is in the list once. Its core has to support playlists.

### Game lists

Each one goes to `.config/retroarch/playlists/{list}.lpl`, with the games that are there.

### Not established

- Where the Steam version on Windows and Linux keeps its folder.

## RetroArch on macOS

Not tried. Runs on: macOS. Rules taken from version: 1.22.2. [Rule file](../../data/rules/retroarch-macos.toml).

### After the export

- Start RetroArch again.
- Choose a core when you start a game for the first time.

### Games not showing up?

- RetroArch reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- A game with several discs is in the list once. Its core has to support playlists.

### Game lists

Each one goes to `Documents/RetroArch/playlists/{list}.lpl`, with the games that are there.

## RetroArch on Windows

Not tried. Runs on: Windows. Rules taken from version: 1.22.2. [Rule file](../../data/rules/retroarch-windows.toml).

### After the export

- Start RetroArch again.
- Choose a core when you start a game for the first time.

### Games not showing up?

- RetroArch reads its playlists when it starts.
- RetroArch finds pictures by the title. A game renamed in RetroArch loses its picture.
- A game with several discs is in the list once. Its core has to support playlists.

### Game lists

Each one goes to `playlists/{list}.lpl`, with the games that are there.

### Not established

- Where the Steam version on Windows and Linux keeps its folder.
