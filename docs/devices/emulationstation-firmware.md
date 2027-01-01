<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# EmulationStation firmware

[All supported devices](../devices.md)

## AmberELEC

Not tried. Runs on: a device's card or drive. Rules taken from version: 20230203 and prereleases of 2026-10. [Rule file](../../data/rules/amberelec.toml).

### Before you export

- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.
- If the device has two cards, use the second one. AmberELEC takes games, system files and saves from it.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- AmberELEC shows only consoles it has a folder for.
- Files that macOS adds, such as ._Game.gba, show up as games. AmberELEC has a tool that removes them.

### Game lists

No source says where AmberELEC keeps collections.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Whether the prereleases of 2026 join two cards.

## ArkOS

Not tried. Runs on: a device's card or drive. Rules taken from version: v2.0.07.31.2025. [Rule file](../../data/rules/arkos.toml).

### Before you export

- Start the device once with a new card. The EASYROMS drive appears only after that.
- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.
- If the device has two cards, use the one it takes games from. The other one is ignored.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- After Switch to SD2 for Roms, only the second card counts.
- The firmware shows only consoles it has a folder for.
- Leave the other files in the console folders alone. Some emulators need them.

### Game lists

No source says where ArkOS keeps collections.

### Not established

- Whether cards sold with cheap handhelds keep the name EASYROMS.

## Batocera

Not tried. Runs on: a device's card or drive. Rules taken from version: v43 to v44. [Rule file](../../data/rules/batocera.toml).

### Before you export

- Quit EmulationStation on the device, or turn the device off and take its drive out.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- Batocera shows only consoles that the device can run.
- Batocera 42 calls three folders otherwise: odyssey2 is o2em, bbcmicro is bbc and astrocade is astrocde.
- If the device takes its games from another drive, export to that drive.

### Game lists

Each one goes to `system/configs/emulationstation/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Whether a new game list shows before it is switched on in the game collection settings.

## dArkOS

Not tried. Runs on: a device's card or drive. Rules taken from version: v11172026. [Rule file](../../data/rules/darkos.toml).

### Before you export

- Start the device once with a new card. The EASYROMS drive appears only after that.
- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.
- If the device has two cards, use the one it takes games from. The other one is ignored.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- After Switch to SD2 for Roms, only the second card counts.
- The firmware shows only consoles it has a folder for.
- Leave the other files in the console folders alone. Some emulators need them.

### Game lists

No source says where dArkOS keeps collections.

### Not established

- Whether cards sold with cheap handhelds keep the name EASYROMS.

## dArkOSRE for the R36S

Not tried. Runs on: a device's card or drive. Rules taken from version: 03082026. [Rule file](../../data/rules/darkosre.toml).

### Before you export

- Start the device once with a new card. The EASYROMS drive appears only after that.
- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.
- If the device has two cards, use the one it takes games from. The other one is ignored.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- The firmware shows only consoles it has a folder for.
- Leave the other files in the console folders alone. Some emulators need them.

### Game lists

No source says where dArkOS keeps collections.

### Not established

- Whether cards sold with cheap handhelds keep the name EASYROMS.
- Whether its EmulationStation keeps other details than the one of dArkOS.

## EmuELEC

Not tried. Runs on: a device's card or drive. Rules taken from version: v4.8. [Rule file](../../data/rules/emuelec.toml).

### Before you export

- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- EmuELEC shows only consoles it has a folder for.
- If a USB drive with games is plugged in, EmuELEC ignores the games on its own card.

### Game lists

No source says where EmuELEC keeps collections.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Where emulators other than RetroArch keep their saves.
- Which files show that a card without the name EEROMS belongs to EmuELEC.

## KNULLI

Not tried. Runs on: a device's card or drive. Rules taken from version: 20260511. [Rule file](../../data/rules/knulli.toml).

### Before you export

- Turn the device off and take the card out, or quit EmulationStation if you export over the network.
- If the device has two cards, use the one that is chosen under Storage device. The other one is ignored.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- KNULLI finds games at most one folder deep.
- A console without games stays hidden.
- Windows and macOS show a card in Linux format as unformatted. Never format it. Export over the network instead.

### Game lists

Each one goes to `system/configs/emulationstation/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Which consoles each device can run.
- Whether a new game list shows before it is switched on in the game collection settings.

## Recalbox 10.0

Not tried. Runs on: a device's card or drive. Rules taken from version: 10.0.7. [Rule file](../../data/rules/recalbox-10.0.toml).

### Before you export

- Turn Recalbox off before you take its drive out, or export over the network with no game running.

### After the export

- Start Recalbox. If it was running, let it read the lists again when it asks.

### Games not showing up?

- Recalbox shows only consoles that the board can run.
- Recalbox shows a picture only when the list names it. It doesn't look for one by file name.
- Favorites, play counts, play times and last played dates that the device has stay as they are. Those of your vault only fill what is missing.
- Recalbox writes its whole list again when it saves. Fields that it doesn't know are lost there and stay in your vault only.

### Game lists

Recalbox makes its collections by itself from the details of the games, and reads none from a file.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.

## Recalbox 10.1 or later

Not tried. Runs on: a device's card or drive. Rules taken from version: 10.1.2. [Rule file](../../data/rules/recalbox-10.1.toml).

### Before you export

- Turn Recalbox off before you take its drive out, or export over the network with no game running.

### After the export

- Start Recalbox. If it was running, let it read the lists again when it asks.

### Games not showing up?

- Recalbox shows only consoles that the board can run.
- Recalbox shows a picture only when the list names it. It doesn't look for one by file name.
- Favorites, play counts, play times and last played dates that the device has stay as they are. Those of your vault only fill what is missing.
- Recalbox writes its whole list again when it saves. Fields that it doesn't know are lost there and stay in your vault only.

### Game lists

Recalbox makes its collections by itself from the details of the games, and reads none from a file.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Whether an upgrade from 10.0 turns the cover in thumbnail into box. The 10.1 reader ignores thumbnail.

## Recalbox 9

Not tried. Runs on: a device's card or drive. Rules taken from version: 9.2.3. [Rule file](../../data/rules/recalbox-9.toml).

### Before you export

- Turn Recalbox off before you take its drive out, or export over the network with no game running.

### After the export

- Start Recalbox. If it was running, let it read the lists again when it asks.

### Games not showing up?

- Recalbox shows only consoles that the board can run.
- Recalbox shows a picture only when the list names it. It doesn't look for one by file name.
- Favorites, play counts, play times and last played dates that the device has stay as they are. Those of your vault only fill what is missing.
- Recalbox writes its whole list again when it saves. Fields that it doesn't know are lost there and stay in your vault only.

### Game lists

Recalbox makes its collections by itself from the details of the games, and reads none from a file.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.

## RetroPie

Not tried. Runs on: a device's card or drive, Linux. Rules taken from version: EmulationStation 2.12.0. [Rule file](../../data/rules/retropie.toml).

### Before you export

- Quit EmulationStation on the device.

### After the export

- Restart EmulationStation.

### Games not showing up?

- EmulationStation reads its lists only when it starts.
- File types count with their exact case, such as .chd and .CHD.
- Windows and macOS can't read RetroPie's own card. Export over the network instead.
- The discs of a game with several discs are in a folder named .multi-disc, which EmulationStation lists only with Show hidden files on.
- A new game list shows only once it is switched on in EmulationStation's game collection settings.

### Game lists

Each one goes to `.emulationstation/collections/custom-{list}.cfg`, with the games that are there.

### Not established

- Where saves are if the user changed RetroArch's save folder.

## ROCKNIX

Not tried. Runs on: a device's card or drive. Rules taken from version: 20261202. [Rule file](../../data/rules/rocknix.toml).

### Before you export

- Quit EmulationStation before you turn the device off. Edits it hasn't saved can't be seen from this computer.

### After the export

- On the device, choose Update gamelists in the game settings, or restart it.

### Games not showing up?

- The card has to be larger than 8 GB, or ROCKNIX ignores it.
- The second card replaces the games on the first one, unless Merged Storage is on.
- Windows and macOS can't read a device with a single card. Export over the network instead.

### Game lists

No source says where ROCKNIX keeps collections.

### Not established

- Whether WebP pictures and videos other than MP4 are shown.
- Which consoles each device can run.
