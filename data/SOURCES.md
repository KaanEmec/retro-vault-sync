# Data sources

## Arcade DAT files

No arcade DAT is shipped. The person opens one from a file. Licences checked on 2026-12-30 in each project's licence file.

| DAT | Used by | Licence | Shipped |
| --- | --- | --- | --- |
| https://github.com/libretro/mame2000-libretro/blob/master/metadata/MAME%200.37b5%20XML.dat | libretro/mame2000 | MAME licence, non-commercial | no |
| https://github.com/libretro/mame2003-libretro/blob/master/metadata/mame2003.xml | libretro/mame2003 | MAME licence, non-commercial | no |
| https://github.com/libretro/mame2003-plus-libretro/blob/master/metadata/mame2003-plus.xml | libretro/mame2003_plus | MAME licence, non-commercial | no |
| https://github.com/libretro/mame2010-libretro/blob/master/metadata/mame2010.xml | libretro/mame2010 | MAME licence, non-commercial | no |
| https://github.com/libretro/mame2015-libretro/blob/master/metadata/mame2015-xml.zip | libretro/mame2015 | MAME licence, non-commercial | no |
| https://github.com/libretro/mame2016-libretro/blob/master/metadata/MAME%200.174%20Arcade%20XML%20DAT.zip | libretro/mame2016 | GPL-2.0-or-later code, no separate grant for the data | no |
| https://www.mamedev.org/release.html | libretro/mame, mame, groovymame | no separate grant for the data | no |
| https://github.com/libretro/FBNeo/tree/master/dats | libretro/fbneo, fbneo | FB Neo licence, non-commercial | no |
| https://github.com/libretro/libretro-database/blob/master/dat/HBMAME.dat | libretro/hbmame | CC BY-SA 4.0 | no |

`arcade-dependencies.tsv` holds the short names from ES-DE's `mamebioses.xml` and `mamedevices.xml` (MIT, commit 6cfa6f8).

## System files

`bios.tsv` holds file names, sizes and hashes only, never file content. Built by `build/bios.py` from:

- libretro core info (MIT, commit 949b1ff)
- libretro database `System.dat` (CC BY-SA 4.0, commit ebd0536). Its hashes keep that licence.
- the BIOS lists of Batocera (fe0c558), KNULLI (57afa66), RetroBat's emulator launcher (38e8e8f) and Recalbox (2e81609). Only facts are taken.

## Emulators

`players.tsv` and `android-players.tsv` are built by `build/players.py` from libretro core info, RetroBat's system list (commit fa66f68), ES-DE's Android rules (MIT, commit 6cfa6f8) and the loaders of the standalone emulators.

## Game database

The database is not in this repository. `build/gamedb-download.sh` fetches the lists and `cargo run --release -p gamedb -- <folder> games.sqlite` builds it. `gamedb/sources.tsv` states the terms of every source in it. Other sources are refused. `gamedb/lists.tsv` maps each list to a console, matched by hand against the names inside the lists (checked on 2026-12-30). `gamedb/retool-LICENSE.txt` is the notice that travels with the Retool clone lists.
