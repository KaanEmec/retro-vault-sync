# Data sources

## Rule files and products

`rules/*.toml` and `products.toml` hold names, paths and short notes written for this project. Each rule file names the public sources it follows under `sources`.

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

`arcade.tsv` lists the set version each emulator expects, from the libretro core info files and the libretro arcade guide, and the versions Batocera and Recalbox ship, read from their package recipes on 2026-12-29. Only facts are taken. The app does not read it: the set it needs per console is `arcade_set` in the folder tables.

`arcade-dependencies.tsv` holds the short names from ES-DE's `mamebioses.xml` and `mamedevices.xml` (MIT, commit 6cfa6f8).

## System files

`bios.tsv` holds file names, sizes and hashes only, never file content. Built by `build/bios.py` from:

- libretro core info (MIT, commit 949b1ff)
- libretro database `System.dat` (CC BY-SA 4.0, commit ebd0536). Its hashes keep that licence.
- the BIOS lists of Batocera (fe0c558), KNULLI (57afa66), RetroBat's emulator launcher (38e8e8f) and Recalbox (2e81609). Only facts are taken. Batocera's list is under LGPL-3.0 and KNULLI's under GPL-2.0-or-later. RetroBat's emulator launcher states no licence. Recalbox has its own, which forbids selling and commercial use. Checked on 2026-12-30.

## Emulators

`players.tsv` and `emulator-names.tsv` are built by `build/players.py` from libretro core info, RetroBat's system list (commit fa66f68) and the loaders of the standalone emulators.

From these loaders only the file types are taken that each emulator opens or refuses. Licences checked on 2026-12-30.

| Emulator | Repository | Commit | Licence |
| --- | --- | --- | --- |
| duckstation | https://github.com/stenzek/duckstation | 7bb58f6f2d8611c245cbf02a1313f16e12c9903b | CC BY-NC-ND 4.0, some files PolyForm Strict 1.0.0 |
| pcsx2 | https://github.com/PCSX2/pcsx2 | f6ed5cb1964a361da08754f734114db96d1c8327 | GPL-3.0 |
| ppsspp | https://github.com/hrydgard/ppsspp | 0dfe44b313d0b2c54d5ec82a7502b4b6492f6910 | GPL-2.0-or-later |
| flycast | https://github.com/flyinghead/flycast | fca27f0acddac84e997ecf4bfb2e6e12a8df8ecc | GPL-2.0 |
| ymir | https://github.com/ymir-emu/Ymir | d82da4045ed643ad84e0752099606293569a1b00 | GPL-3.0 |
| dolphin | https://github.com/dolphin-emu/dolphin | 35ac3a3a4245b32ac52cca60a8d33a63e73018ac | GPL-2.0-or-later, some parts under other licences |
| cemu | https://github.com/cemu-project/Cemu | f1e764eabd1c14e367659ba1fae3b03383105ed2 | MPL-2.0 |
| azahar | https://github.com/azahar-emu/azahar | 5c3ef4568bb8308ff879e52927cf3a478b74f60e | GPL-3.0 |
| xemu | https://github.com/xemu-project/xemu | aebf21894f2b7260e736827943f7e1d8d9b041bd | GPL-2.0 |
| xenia-canary | https://github.com/xenia-canary/xenia-canary | 9f27f985e48f4732891073d14dc2b10e4cd31c0d | BSD-3-Clause |
| ryujinx | https://codeberg.org/Software_arch/Ryubing | a82350bb774f70fcbd41c9987bf67a3775409963 | MIT |

## Game database

The database is not in this repository. `build/gamedb-download.sh` fetches the lists and `cargo run --release -p gamedb -- <folder> games.sqlite` builds it. `gamedb/sources.tsv` states the terms of every source in it. Other sources are refused. `gamedb/lists.tsv` maps each list to a console, matched by hand against the names inside the lists (checked on 2026-12-30). `gamedb/retool-LICENSE.txt` is the notice that travels with the Retool clone lists.

## Consoles and folders

`systems.tsv` and `folders/*.tsv` are built by `build/systems.py` from the files below. Only facts are taken: folder names, file types and emulator names. The names of consoles, the rules for shared folders and the list of folders left out are our own, in `build/`.

Miyoo publishes no list for its stock system, so `miyoo-stock` uses the consoles built into Onion, which replaced that system. ArkOS published its last lists in 2020, so `arkos` uses dArkOS for the same devices, by the same author.

`default_emulator` is what the launcher starts when nobody chose anything. Where it depends on the device, the most common one comes first and `emulator_note` says the rest. ES-DE's is the first command of its list. RetroArch has none: it asks for a core on the first start (`menu/cbs/menu_cbs_ok.c`, v1.22.2). RetroPie's come from its package scripts, read for six kinds of devices. Miyoo's and Anbernic's stock systems publish no list, and GarlicOS keeps its own on the card, so theirs aren't known.

| Source | Repository | Commit | Licence |
| --- | --- | --- | --- |
| es-de | https://gitlab.com/es-de/emulationstation-de | 6cfa6f8d830fe913e30112e9041d62bb185d4741 | MIT |
| retrodeck | https://github.com/RetroDECK/ES-DE | 8cb4a95e5fb5b1878ad5ae327f72519cbe4487dc | MIT |
| emudeck | https://github.com/dragoonDorise/EmuDeck | ad84bdb803a4b02a1804da86aebae2b28a22bca3 | GPL-3.0 |
| emudeck-windows | https://github.com/EmuDeck/emudeck-we | a64e0c3fcdff2b511820d9f77afc2382fdc2ac20 | GPL-3.0 |
| batocera | https://github.com/batocera-linux/batocera.linux | fe0c55834ab1541c40688d777a5fc2a9c8eb2728 | LGPL-3.0 |
| knulli | https://github.com/knulli-cfw/knulli-linux | 57afa662009641d181f57241bcc480119b131530 | GPL-2.0-or-later |
| retrobat | https://github.com/RetroBat-Official/retrobat | fa66f6874a67acdb6f3674cbf60c4496d7f9fe26 | LGPL-3.0, the project as a whole CC BY-NC-SA 4.0 |
| retropie | https://github.com/RetroPie/RetroPie-Setup | 506a49909ffcf5b10219b6abfd7f279740035785 | GPL-3.0 |
| darkos | https://github.com/christianhaitian/dArkOS | 03847ff9bfdec0b9224e1f0428a48fff0bd9f047 | per component, no single licence |
| darkosre | https://github.com/southoz/dArkOSRE-R36 | 3f372c85aa53a26b265c3dc0c2661ec0fae5faf0 | none stated |
| rocknix | https://github.com/ROCKNIX/distribution | 434bb0281d03eecbca42fcb17e7d8da65f0d2fbe | GPL-2.0 |
| amberelec | https://github.com/AmberELEC/AmberELEC | 66feb7579b600ed1bd38802b98d5b2521008d8b7 | GPL-2.0-or-later |
| emuelec | https://github.com/EmuELEC/EmuELEC | 7051dda96e3e0fe2d205efb9f68aa9f9eef277c8 | GPL-2.0-or-later |
| onion | https://github.com/OnionUI/Onion | 07505ea58c7bba698d6b9220ff43946a43cac76b | GPL-3.0 |
| trimui | https://github.com/rulerofoz/AnotherStockMix | a8f7628818df9a8c1e6c265988913b5bf1f2ac21 | none stated |
| crossmix | https://github.com/cizia64/CrossMix-OS | 206d612fdef83972ed54a17de955125d0c0b3528 | GPL-3.0 |
| spruceos | https://github.com/spruceUI/spruceOS | 0b785e136b81d9065521f2924d16f9e6f95c8fcf | CC BY-NC 4.0 |
| allium | https://github.com/goweiwen/Allium | a82a8a722792e140c4dfbb4b1864a23c95949e81 | MIT |
| koriki | https://github.com/Rparadise-Team/Koriki | ede9c3bcefb10c791624ee8d6c612f28c4a8e983 | none stated |
| minui | https://github.com/shauninman/MinUI | dbf89435a5179788418ff3573042cf9c7e75d9e0 | none stated |
| nextui | https://github.com/LoveRetro/NextUI | b6ec1343c0a2636ddaf2502fde52cff237c67377 | PolyForm Noncommercial 1.0.0 |
| myminui | https://github.com/Turro75/MyMinUI | 2d73a4662cd5d07bbd1127a62394106b1f141de9 | none stated |
| pakui | https://github.com/tenlevels/PakUI | 52dc699f28fefa1489ddf9c9a7addd2163633271 | empty licence file |
| muos | https://github.com/MustardOS/mustardos.github.io | e094162355f44cb3f6e58737eaa60304ea1a71e0 | MIT |
| anbernic-stock | https://github.com/cbepx-me/Anbernic-H700-RG-xx-StockOS-Modification | 9511ace9e40a6aea4d4cbf2d6a4215c3541ac2f4 | none stated |
| garlicos | https://github.com/prosthetichead/GarlicPress | 8b6f77811822993d060e4c2812c4b2f4946eef33 | MIT |
| libretro-database | https://github.com/libretro/libretro-database | ebd053693daaf0b355afad39ef9a0d4d0c892f2f | CC BY-SA 4.0 |

## Ids at sites online

`online-ids.tsv` gives each console's own id at the sites that the app asks online (J22.1). `build/online_ids.py` builds it from the files below, read on 2026-12-31, and prints where they disagree. Only facts are taken.

- `screenscraper` comes from the tables of Skyscraper and of ES-DE, at the commit of the table above. Where both have an id and they differ, Skyscraper's names the board itself and is taken: Atomiswave 53, Naomi 56 and 64DD 122, where ES-DE has arcade or Nintendo 64. ScreenScraper's own list, `systemesListe.php`, needs a developer login, so the app checks the table against it when it first asks.
- `libretro_thumbnails` keeps those libretro database names of `systems.tsv` that are folders of the libretro thumbnails. 19 names have no folder there, such as `Sony - PlayStation Portable (PSN)` and `Nintendo - Wii (Digital)`; the script prints them.

| Source | Repository | Commit | Licence |
| --- | --- | --- | --- |
| skyscraper | https://github.com/Gemba/skyscraper | bcc67fd7ed8343194225d5287550dfdbf56e1390 | GPL-3.0 |
| libretro-thumbnails | https://github.com/libretro-thumbnails/libretro-thumbnails | 135901b4649aaa237a6968b897061f1b2b098a87 | none stated |
