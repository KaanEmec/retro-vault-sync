#!/usr/bin/env python3
"""Builds data/arcade.tsv (set version each emulator expects, and the licence of its DAT)
and data/arcade-dependencies.tsv (short names that are BIOS or device sets, not games).

Usage, from the repository root: python3 -I data/build/arcade.py <cache folder>
No DAT is shipped: the person opens one from a file. See data/SOURCES.md.
"""
import os, sys, urllib.request
import xml.etree.ElementTree as ET

ESDE = "https://gitlab.com/es-de/emulationstation-de/-/raw/6cfa6f8d830fe913e30112e9041d62bb185d4741/resources/MAME"
INPUTS = {"mamebioses.xml": f"{ESDE}/mamebioses.xml", "mamedevices.xml": f"{ESDE}/mamedevices.xml"}

LR = "https://github.com/libretro"
OLD_MAME = "MAME licence, non-commercial"
FBNEO = "FB Neo licence, non-commercial"
# (emulator, version, family, fixed or moving, DAT, DAT licence)
# Versions from the core info files and the libretro arcade guide. "own" moves with the core.
CORES = [
    ("libretro/mame2000", "0.37b5", "mame", "fixed", f"{LR}/mame2000-libretro/blob/master/metadata/MAME%200.37b5%20XML.dat", OLD_MAME),
    ("libretro/mame2003", "0.78", "mame", "fixed", f"{LR}/mame2003-libretro/blob/master/metadata/mame2003.xml", OLD_MAME),
    ("libretro/mame2003_plus", "own, from 0.78", "mame", "moving", f"{LR}/mame2003-plus-libretro/blob/master/metadata/mame2003-plus.xml", OLD_MAME),
    ("libretro/mame2009", "0.135u4", "mame", "fixed", "", ""),
    ("libretro/mame2010", "0.139", "mame", "fixed", f"{LR}/mame2010-libretro/blob/master/metadata/mame2010.xml", OLD_MAME),
    ("libretro/mame2015", "0.160", "mame", "fixed", f"{LR}/mame2015-libretro/blob/master/metadata/mame2015-xml.zip", OLD_MAME),
    ("libretro/mame2016", "0.174", "mame", "fixed", f"{LR}/mame2016-libretro/blob/master/metadata/MAME%200.174%20Arcade%20XML%20DAT.zip", "GPL-2.0-or-later code, no separate grant for the data"),
    ("libretro/mame", "the build's own", "mame", "moving", "https://www.mamedev.org/release.html", "no separate grant for the data"),
    ("mame", "the build's own", "mame", "moving", "https://www.mamedev.org/release.html", "no separate grant for the data"),
    ("groovymame", "the build's own", "mame", "moving", "https://www.mamedev.org/release.html", "no separate grant for the data"),
    ("libretro/fbneo", "the core's commit", "fbneo", "moving", f"{LR}/FBNeo/tree/master/dats", FBNEO),
    ("fbneo", "the build's own", "fbneo", "moving", f"{LR}/FBNeo/tree/master/dats", FBNEO),
    ("libretro/fbalpha2012", "0.2.97", "fba", "fixed", "", ""),
    ("libretro/fbalpha2012_cps1", "0.2.97", "fba", "fixed", "", ""),
    ("libretro/fbalpha2012_cps2", "0.2.97", "fba", "fixed", "", ""),
    ("libretro/fbalpha2012_cps3", "0.2.97", "fba", "fixed", "", ""),
    ("libretro/fbalpha2012_neogeo", "0.2.97", "fba", "fixed", "", ""),
    ("libretro/hbmame", "the core's commit", "hbmame", "moving", f"{LR}/libretro-database/blob/master/dat/HBMAME.dat", "CC BY-SA 4.0"),
]
# What a distribution ships, read from its package recipes on 2026-12-29.
# (list, emulator, version, family, fixed or moving)
DISTROS = [
    ("batocera", "libretro/mame", "0.289", "mame", "moving"),
    ("batocera", "groovymame", "0.289", "mame", "moving"),
    ("recalbox", "libretro/mame", "0.278 0.287", "mame", "moving"),
]


def fetch(cache, name):
    path = os.path.join(cache, name)
    if not os.path.exists(path):
        request = urllib.request.Request(INPUTS[name], headers={"User-Agent": "data-build"})
        with urllib.request.urlopen(request, timeout=90) as response:
            body = response.read(5_000_000)
        with open(path, "wb") as out:
            out.write(body)
    with open(path, "rb") as f:
        return f.read()


def write(name, header, rows):
    with open(f"data/{name}", "w", encoding="utf-8", newline="") as out:
        for row in [header, *rows]:
            out.write("\t".join(row) + "\n")


def main(cache):
    os.makedirs(cache, exist_ok=True)
    versions = [("any", *row) for row in CORES] + [(*row, "", "") for row in DISTROS]
    write("arcade.tsv", ("list", "emulator", "version", "family", "change", "dat", "dat_licence"), versions)
    names = []
    for file, kind in (("mamebioses.xml", "bios"), ("mamedevices.xml", "device")):
        # ES-DE's files have several top-level elements, so they are wrapped in one.
        text = fetch(cache, file).decode("utf-8-sig").split("?>", 1)[-1]
        names += [(e.text.strip(), kind) for e in ET.fromstring(f"<all>{text}</all>").iter(kind)]
    write("arcade-dependencies.tsv", ("name", "kind"), names)


if __name__ == "__main__":
    main(sys.argv[1])
