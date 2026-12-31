<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# LaunchBox

[All supported devices](../devices.md)

## LaunchBox

Not tried. Runs on: Windows. Rules taken from version: 13.x to 14.1. [Rule file](../../data/rules/launchbox.toml).

### Before you export

- Close LaunchBox and Big Box. They write their lists when they close.

### After the export

- Start LaunchBox again.
- If pictures are missing, choose Tools, Refresh All Images.

### Games not showing up?

- LaunchBox starts a new game with the emulator that it has for the platform. The report names each platform without one.
- A game that you added in LaunchBox keeps its title there, because its pictures are named after it.
- BIOS files belong to each emulator. The export doesn't copy them.

### Game lists

The app doesn't write LaunchBox's playlists yet.

### Not established

- Whether LaunchBox's automatic import of new files adds the discs of a playlist as games of their own.
- Whether LaunchBox fills in the date when a game was added. The export leaves it out.
- Where saves are. Each emulator uses its own folder.
