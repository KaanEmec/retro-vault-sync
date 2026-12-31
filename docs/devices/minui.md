<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# MinUI and its relatives

[All supported devices](../devices.md)

## Cannoli

Not tried. Runs on: Android. Rules taken from version: 1.9.1. [Rule file](../../data/rules/cannoli.toml).

### Before you export

- Close Cannoli on the device.

### After the export

- Start Cannoli again.

### Games not showing up?

- Choose Cannoli's own folder, which holds Roms, Art and Config.
- Cannoli lists every file. A game with many files, such as a GDI image or an installed DOS game, becomes a folder with all of them. As CHD or ZIP it is one game.
- Cannoli has no emulator of its own for some consoles, such as N64 and PS2. Install an app for them.

### Game lists

Cannoli keeps its collections in its own database, which the app never writes.

### Not established

- Whether Cannoli looks for new games in every console folder when it starts.

## MinUI

Not tried. Runs on: a device's card or drive. Rules taken from version: 20251127-1. [Rule file](../../data/rules/minui.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A console folder needs its short name in brackets, such as (GBA).
- A console shows up only when the device has an emulator for that short name.

### Game lists

Each one goes to `Collections/{list}.txt`, with the games that are there.

## MyMinUI

Not tried. Runs on: a device's card or drive. Rules taken from version: 20260805. [Rule file](../../data/rules/myminui.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A console folder needs its short name in brackets, such as (GBA).
- A console shows up only when the device has an emulator for that short name.

### Game lists

Each one goes to `Collections/{list}.txt`, with the games that are there.

## NextUI

Not tried. Runs on: a device's card or drive. Rules taken from version: 6.15.0. [Rule file](../../data/rules/nextui.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A console folder needs its short name in brackets, such as (GBA).
- A console shows up only when the device has an emulator for that short name.

### Game lists

Each one goes to `Collections/{list}.txt`, with the games that are there.

## PakUI

Not tried. Runs on: a device's card or drive. Rules taken from version: 52dc699. [Rule file](../../data/rules/pakui.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- A console folder needs its short name in brackets, such as (GBA).
- A console shows up only when the device has an emulator for that short name.

### Game lists

Each one goes to `Collections/{list}.txt`, with the games that are there.
