#!/usr/bin/env python3
"""Builds data/online-ids.tsv: each console's own id at the sites that the app asks online.

Usage, from the repository root: python3 -I data/build/online_ids.py <cache folder>

The pinned files are fetched with git into the cache folder on the first run. Nothing from them is
executed. Needs Python 3.9 and git.

- screenscraper: ScreenScraper's system id. ES-DE and Skyscraper each keep a table of them. Where both
  have one and they differ, Skyscraper's is taken, because it names the board itself (Naomi, not
  arcade in general). The differences are printed. ScreenScraper's own list, systemesListe.php, needs a
  developer login, so the app checks the table against it when it first asks (J22.2).
- libretro_thumbnails: the folders of the libretro thumbnails among the console's libretro database
  names in data/systems.tsv. The folders are the submodules of the thumbnails repository.
"""
import csv, os, re, subprocess, sys
import xml.etree.ElementTree as ET

DATA = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.abspath(sys.argv[1])
SOURCES = {
    "es-de": ("https://gitlab.com/es-de/emulationstation-de", "6cfa6f8d830fe913e30112e9041d62bb185d4741",
              ["/es-app/src/PlatformId.h", "/es-app/src/PlatformId.cpp", "/es-app/src/scrapers/ScreenScraper.cpp",
               "/resources/systems/linux/es_systems.xml"]),
    "skyscraper": ("https://github.com/Gemba/skyscraper", "bcc67fd7ed8343194225d5287550dfdbf56e1390",
                   ["/platforms_idmap.csv"]),
    "libretro-thumbnails": ("https://github.com/libretro-thumbnails/libretro-thumbnails",
                            "135901b4649aaa237a6968b897061f1b2b098a87", ["/.gitmodules"]),
}


def git(*args):
    subprocess.run(["git", *args], check=True, capture_output=True)


def read(name, path):
    repository, commit, files = SOURCES[name]
    folder = os.path.join(CACHE, name)
    if not os.path.isdir(folder):
        git("init", "-q", folder)
        git("-C", folder, "remote", "add", "origin", repository)
        git("-C", folder, "sparse-checkout", "set", "--no-cone", *files)
        git("-C", folder, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
        git("-C", folder, "checkout", "-q", commit)
    with open(os.path.join(folder, path), encoding="utf-8") as f:
        return f.read()


def es_de():
    """System name to ScreenScraper id, through ES-DE's platforms."""
    enum = re.search(r"enum PlatformId[^{]*\{(.*?)\}", read("es-de", "es-app/src/PlatformId.h"), re.S).group(1)
    enum = [e.split("=")[0].strip() for e in re.sub(r"//.*", "", enum).split(",") if e.strip()]
    names = re.search(r"platformNames \{(.*?)\};", read("es-de", "es-app/src/PlatformId.cpp"), re.S).group(1)
    platform = dict(zip(enum, re.findall(r'^\s*"([^"]+)",', names, re.M)))
    table = re.search(r"screenscraper_platformid_map \{(.*?)\};", read("es-de", "es-app/src/scrapers/ScreenScraper.cpp"), re.S)
    ids = {platform[name]: number for name, number in re.findall(r"\{(\w+),\s*(\d+)\}", table.group(1))}
    systems = ET.fromstring(re.sub(r"<!--.*?-->", "", read("es-de", "resources/systems/linux/es_systems.xml"), flags=re.S))
    found = {}
    for system in systems.findall("system"):
        platforms = [p.strip() for p in system.findtext("platform").split(",")]
        known = [ids[p] for p in platforms if p in ids]
        if known:
            found[system.findtext("name")] = known[0]
    return found


def skyscraper():
    found = {}
    for line in read("skyscraper", "platforms_idmap.csv").splitlines():
        cells = line.split(",")
        if len(cells) > 1 and not line.startswith(("#", "folder")) and cells[1].strip() not in ("", "-1"):
            found[cells[0]] = cells[1].strip()
    return found


def main():
    with open(os.path.join(DATA, "systems.tsv"), encoding="utf-8") as f:
        systems = list(csv.DictReader(f, delimiter="\t"))
    esde, sky = es_de(), skyscraper()
    folders = set(re.findall(r"^\s*path = (.+)$", read("libretro-thumbnails", ".gitmodules"), re.M))
    rows = []
    for system in systems:
        id = system["id"]
        if id in esde and id in sky and esde[id] != sky[id]:
            print(f"{id}: ES-DE {esde[id]}, Skyscraper {sky[id]}, taken {sky[id]}")
        screenscraper = sky.get(id) or esde.get(id, "")
        databases = [name for name in system["libretro_db"].split("; ") if name]
        for name in databases:
            if name not in folders:
                print(f"{id}: no thumbnails for {name}")
        thumbnails = "; ".join(name for name in databases if name in folders)
        if screenscraper or thumbnails:
            rows.append([id, screenscraper, thumbnails])
    with open(os.path.join(DATA, "online-ids.tsv"), "w", encoding="utf-8", newline="") as f:
        f.write("system\tscreenscraper\tlibretro_thumbnails\n")
        f.writelines("\t".join(row) + "\n" for row in rows)


main()
