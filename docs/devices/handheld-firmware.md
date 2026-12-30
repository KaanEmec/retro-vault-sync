<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Handheld firmware with picture folders

[All supported devices](../devices.md)

## Allium

Not tried. Runs on: a device's card or drive. Rules taken from version: 1.0.2. [Rule file](../../data/rules/allium.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- Allium reads a game list again only when its size changed.

### Game lists

No source says how Allium keeps collections.

## Anbernic stock

Not tried. Runs on: a device's card or drive. Rules taken from version: 20261129. [Rule file](../../data/rules/anbernic-stock.toml).

### After the export

- Restart the device. This step is not confirmed.

### Games not showing up?

- Look on the card you copied to. The two cards are listed separately.

### Game lists

Anbernic's own firmware has no collections of its own.

### Not established

- Which emulator starts the games of each console.

## CrossMix

Not tried. Runs on: a device's card or drive. Rules taken from version: 1.3.0. [Rule file](../../data/rules/crossmix.toml).

### After the export

- For a console that was empty before, run the EmuCleaner app.

### Games not showing up?

- Press MENU on the device and choose Refresh Roms.
- Run the EmuCleaner app if a whole console is missing.

### Game lists

CrossMix's collections in Best are libraries of their own, with shortcut files and pictures, which the app doesn't write yet.

## GarlicOS

Not tried. Runs on: a device's card or drive. Rules taken from version: 1.x. [Rule file](../../data/rules/garlicos.toml).

### After the export

- Restart the device. This step is not confirmed.

### Games not showing up?

- BIOS files must be on the same card as the games.

### Game lists

GarlicOS has no collections of its own.

### Not established

- Which emulator starts the games of each console.
- Which half of the screen a theme leaves free for covers. They are centred.

## Koriki

Not tried. Runs on: a device's card or drive. Rules taken from version: 1.7.2. [Rule file](../../data/rules/koriki.toml).

### After the export

- Restart the device. This step is not confirmed.

### Games not showing up?

- Koriki finds a game by its folder and its file type.
- Where games and BIOS files go: https://github.com/Rparadise-Team/Koriki/wiki/En:-02.-Content-installation

### Game lists

No source says how Koriki keeps collections.

### Not established

- Whether Koriki lists games in subfolders.

## Miyoo stock

Not tried. Runs on: a device's card or drive. Rules taken from version: unknown. [Rule file](../../data/rules/miyoo-stock.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- Press SELECT in a game list and choose Refresh all roms.
- Some consoles show up only after their package is installed on the device.
- Games in subfolders show their file names.

### Game lists

Miyoo's own firmware has no collections of its own.

### Not established

- Which emulator starts the games of each console.

## Onion

Not tried. Runs on: a device's card or drive. Rules taken from version: 4.3.1-1. [Rule file](../../data/rules/onion.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- Press SELECT in a game list and choose Refresh all roms.
- Some consoles show up only after their package is installed on the device.
- Games in subfolders show their file names.

### Game lists

Onion has no collections of its own.

## spruceOS

Not tried. Runs on: a device's card or drive. Rules taken from version: 4.7.0. [Rule file](../../data/rules/spruceos.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- Open the console again. New files are found in the background.

### Game lists

No source says how spruceOS's Collections/collections.json names a game's file, so the app doesn't write it yet.

## TrimUI stock

Not tried. Runs on: a device's card or drive. Rules taken from version: 1.1.1. [Rule file](../../data/rules/trimui.toml).

### After the export

The rules name no step for this target.

### Games not showing up?

- Press MENU on the device and choose Refresh Roms.

### Game lists

TrimUI's own firmware has no collections of its own.
