<!-- Made from data/rules/. Don't edit. Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->

# Steam

[All supported devices](../devices.md)

## Steam with Steam ROM Manager

Not tried. Runs on: Linux, Windows, macOS. Rules taken from version: 2.6.3. [Rule file](../../data/rules/steam-rom-manager.toml).

### After the export

- In Steam ROM Manager, add a parser of the type Manual for the folder Emulation/steam-rom-manager/manifests.
- Set its local artwork as in Games not showing up, then press Preview and Save to Steam.
- Start Steam again.

### Games not showing up?

- The parser's local artwork: Emulation/steam-rom-manager/tall/${title}.@(png|jpg), and the same with long, hero and logo, each in its own field. Use the whole path.
- Set the parser's title modifier to ${title}, or Steam shows other titles than the vault.
- Steam ROM Manager removes a game from Steam when it is no longer in the list.
- Steam starts each game with the command in the list: EmuDeck's RetroArch, or the one you entered. A command you change in the list stays at the next export.

### Game lists

Steam ROM Manager's Manual parser takes no collections, and the app never writes Steam's own files.

### Not established

- How many shortcuts make Steam slow. The app warns above 500.
- Whether Steam on macOS runs the command through sh, as Steam ROM Manager assumes.
- Whether a Steam library folder on a memory card counts as Steam's folder. Only the folder with config/loginusers.vdf is refused.
