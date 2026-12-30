#!/usr/bin/env python3
"""Builds data/players.tsv (which emulator opens which file type), data/emulator-names.tsv
(other names of the same emulators) and data/android-players.tsv (Android emulators and how
each is handed a game).

Usage, from the repository root: python3 -I data/build/players.py <cache folder>
Missing inputs are downloaded into the cache folder at the pinned commits below.
"""
import collections, csv, io, os, re, sys, tarfile, urllib.request
import xml.etree.ElementTree as ET

ESDE = "https://gitlab.com/es-de/emulationstation-de/-/raw/6cfa6f8d830fe913e30112e9041d62bb185d4741/resources/systems/android"
INPUTS = {
    "core-info.tar.gz": "https://codeload.github.com/libretro/libretro-core-info/tar.gz/949b1ff",
    "retrobat-es_systems.cfg": "https://raw.githubusercontent.com/RetroBat-Official/retrobat/fa66f68/system/templates/emulationstation/es_systems.cfg",
    "es-find-android.xml": f"{ESDE}/es_find_rules.xml",
    "es-systems-android.xml": f"{ESDE}/es_systems.xml",
}
SYSTEMS = {"genesis": "megadrive", "megacd": "segacd", "tg16": "pcengine", "tg-cd": "pcenginecd",
           "famicom": "nes", "sfc": "snes", "gamecube": "gc", "3ds": "n3ds"}
# Databases of arcade sets. The consoles that share them are asked for as "arcade".
ARCADE = ("MAME", "FBNeo", "FB Alpha")
# Cores of arcade sets that name no database.
ARCADE_CORES = r"fbalpha|fbneo|mame"

# Container support of standalone emulators, from their loaders and docs:
# DuckStation util/cd_image.cpp, PCSX2 CDVD, PPSSPP Core/Loaders.cpp, Flycast linux-dist/main.cpp,
# Ymir's loader list, Dolphin UICommon/GameFileCache.cpp, Cemu TitleList/TitleInfo.cpp,
# Azahar core/loader, xemu ui/xemu-settings.cc, Xenia Canary emulator.cc, Ryujinx ApplicationLibrary.cs.
# A type in neither list is not known. (emulator, systems, opens, refuses)
STANDALONE = [
    ("duckstation", "psx", "bin cue iso chd pbp ccd img mds mdf ecm m3u", "cso zso gz gdi cdi zip 7z"),
    ("pcsx2", "ps2", "bin iso chd cso zso gz img mdf", "cue ccd mds pbp ecm gdi cdi m3u zip 7z"),
    ("ppsspp", "psp", "iso chd cso pbp zip", "cue ccd mds gz ecm gdi cdi m3u 7z"),
    ("ppsspp", "psx", "bin cue iso chd pbp ccd img mds mdf", "gz ecm gdi cdi m3u zip 7z"),
    ("flycast", "dreamcast", "bin cue chd gdi cdi zip 7z", "iso cso zso gz pbp ccd mds ecm m3u"),
    ("flycast", "naomi naomi2 atomiswave", "zip 7z", ""),
    ("ymir", "saturn", "bin cue iso chd ccd img mds mdf", "cso zso gz pbp ecm gdi cdi m3u zip 7z"),
    ("dolphin", "gc wii", "gcm iso tgc bin ciso gcz wbfs wia rvz nfs wad dol elf json", "zip 7z chd"),
    ("cemu", "wiiu", "rpx wua wuhb wud wux iso tmd", "cia zip"),
    ("azahar", "n3ds", "3ds cci cxi app 3dsx elf axf z3dsx zcci zcxi bcci bcxi", "cia zcia bcia"),
    ("xemu", "xbox", "iso xiso", "xbe chd cso zar"),
    ("xenia-canary", "xbox360", "xex iso zar", ""),
    ("eden", "switch", "nsp xci nca nro nso", ""),
    ("ryujinx", "switch", "nsp pfs0 xci nca nro nso", "nsz xcz"),
    ("rpcs3", "ps3", "iso", "pkg"),
    ("shadps4", "ps4", "zar", "pkg"),
    ("melonds", "nds", "nds srl dsi ids zst zip 7z rar tar", ""),
    ("mgba", "gb gbc gba", "gb gbc gba zip 7z", ""),
    ("mesence", "nes snes gb gbc gba pcengine mastersystem wonderswan", "zip 7z", ""),
    ("ares", "nes snes gb gbc gba n64 megadrive mastersystem pcengine", "zip 7z", ""),
]


# Names that launchers use and the cores' info files don't have: other spellings, and builds for one device
# that take the same games and BIOS files. Forks of their own stay unknown.
ALIASES = {
    "libretro/81": ["EightyOne", "zx81"],
    "libretro/ep128emu_core": ["ep128emu"],
    "libretro/fake08": ["Fake8"],
    "libretro/fbneo": ["FinalBurn Neo", "fbn_minui", "fbneo_xtreme_amped", "km_fbneo_xtreme_amped"],
    "libretro/flycast": ["flycast2021", "flycast2021le", "flycast_xtreme", "flycastvl"],
    "libretro/gambatte": ["gambatte_gb", "gambatte_plus"],
    "libretro/genesis_plus_gx": ["genesis_plus_gx_EX", "genesis_plus_gx_expanded", "genesisplusgx-expanded"],
    "libretro/gpsp": ["gpsp_plus"],
    "libretro/gw": ["Handheld Electronic"],
    "libretro/mame2003_plus": ["mame078plus"],
    "libretro/mame2010": ["mame0139"],
    "libretro/mednafen_ngp": ["Beetle NeoPop", "B. NeoPop"],
    "libretro/mednafen_wswan": ["Beetle Cygne", "B. Cygne"],
    "libretro/nestopia": ["Nestopia UE"],
    "libretro/vice_x64": ["VICE x64 Fast"],
    "libretro/vice_x64sc": ["VICE x64sc Accurate"],
    "libretro/x1": ["X Millennium"],
    "libretro/yabasanshiro": ["yabasanshiro_libretro"],
    "azahar": ["Azahar Shortcut"],
    "dolphin": ["dolphin-gui"],
    "eden": ["Eden Nightly"],
    "melonds": ["melonDS Nightly"],
    "oricutron": ["oricutron-atmos"],
    "pcsx2": ["pcsx2-16", "pcsx2-nogui"],
    "ppsspp": ["PPSSPPSDL", "PPSSPP 1.17.1 - OpenGL"],
    "rpcs3": ["RPCS3 Directory", "RPCS3 Game Serial", "RPCS3 ISO", "RPCS3 Shortcut"],
    "ryujinx": ["Ryubing"],
    "shadps4": ["ShadPS4 Shortcut", "ShadPS4 Shortcuts", "shadPS4 Game Serial", "shadPS4 eboot.bin"],
    "xenia-canary": ["xenia-manager"],
    "xroar": ["XRoar CoCo 2 NTSC", "XRoar CoCo 2 PAL", "XRoar Dragon 32", "XRoar Dragon 64", "xroar-cocous"],
}


def fetch(cache, name):
    path = os.path.join(cache, name)
    if not os.path.exists(path):
        request = urllib.request.Request(INPUTS[name], headers={"User-Agent": "data-build"})
        with urllib.request.urlopen(request, timeout=90) as response:
            body = response.read(20_000_000)
        with open(path, "wb") as out:
            out.write(body)
    with open(path, "rb") as f:
        return f.read()


def write(name, header, rows):
    with open(f"data/{name}", "w", encoding="utf-8", newline="") as out:
        for row in [header, *dict.fromkeys(tuple(r) for r in rows)]:
            out.write("\t".join(row) + "\n")


def types(text, separator=r"[\s|,]+"):
    found = (t.lstrip(".").lower() for t in re.split(separator, text or ""))
    return " ".join(dict.fromkeys(t for t in found if t and t != "/"))


def cores(archive):
    """The info file of each core: (core, info, consoles)."""
    databases = collections.defaultdict(list)
    with open("data/systems.tsv", encoding="utf-8") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            for db in filter(None, (r["libretro_db"] or "").split("; ")):
                databases[db].append(SYSTEMS.get(r["id"], r["id"]))
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        for member in sorted(tar.getmembers(), key=lambda m: m.name):
            if not (member.isfile() and member.name.endswith("_libretro.info")):
                continue
            core = os.path.basename(member.name)[:-len("_libretro.info")]
            if core.startswith("00_"):
                continue
            text = tar.extractfile(member).read().decode("utf-8", "replace")
            info = dict(re.findall(r'^(\w+)\s*=\s*"(.*)"', text, re.M))
            systems = [s for d in info.get("database", "").split("|")
                       for s in (["arcade"] if d.startswith(ARCADE) else databases.get(d, []))]
            if re.match(ARCADE_CORES, core): systems.append("arcade")
            yield core, info, " ".join(dict.fromkeys(systems))


def retrobat_refusals(source):
    """What RetroBat's own system list says an emulator or core must not be given."""
    for system in ET.fromstring(source).iter("system"):
        name = system.findtext("name")
        name = SYSTEMS.get(name, name)
        for emulator in system.iter("emulator"):
            yield from refusals(name, emulator)


def refusals(system, emulator):
    name = emulator.get("name")
    whole = set(types(emulator.get("incompatible_extensions")).split())
    by_core = {c.text: whole | set(types(c.get("incompatible_extensions")).split()) for c in emulator.iter("core")}
    if name == "libretro":
        for core, refused in by_core.items():
            if refused:
                yield (f"libretro/{core}", "retrobat", system, "", " ".join(sorted(refused)))
        return
    # A standalone emulator refuses a type when all its cores do. Others are listed per core.
    common = set.intersection(*by_core.values()) if by_core else whole
    if common:
        yield (name, "retrobat", system, "", " ".join(sorted(common)))
    for core, refused in by_core.items():
        if refused - common:
            yield (f"{name}/{core}", "retrobat", system, "", " ".join(sorted(refused - common)))


ACCESS = [("%ROMSAF%", "folder-grant"), ("%ROMPROVIDER%", "one-file"), ("%INJECT%", "contents"),
          ("%FILEINJECT%", "contents"), ("%ROM%", "all-files")]


def android(find_rules, systems):
    packages = {}
    for emulator in ET.fromstring(find_rules).iter("emulator"):
        packages[emulator.get("name")] = [e.text.strip().partition("/") for e in emulator.iter("entry")]
    for system in ET.fromstring(systems).iter("system"):
        name = system.findtext("name")
        for command in system.findall("command"):
            text = command.text or ""
            used = re.match(r"%EMULATOR_([^%]+)%", text)
            if not used or used[1] == "RETROARCH":
                continue
            access = next((a for token, a in ACCESS if token in text), "none")
            for package, _, activity in packages.get(used[1], []):
                yield (SYSTEMS.get(name, name), command.get("label") or used[1], package, activity, access)


def main(cache):
    os.makedirs(cache, exist_ok=True)
    known = list(cores(fetch(cache, "core-info.tar.gz")))
    rows = [(f"libretro/{core}", "any", systems, types(info.get("supported_extensions")), "") for core, info, systems in known]
    rows += [(e, "any", s, yes, no) for e, s, yes, no in STANDALONE]
    rows += list(retrobat_refusals(fetch(cache, "retrobat-es_systems.cfg")))
    names = {f"libretro/{core}": [info["corename"]] for core, info, _ in known if "corename" in info}
    for emulator, others in ALIASES.items():
        names.setdefault(emulator, []).extend(others)
    write("emulator-names.tsv", ("emulator", "names"), [(e, " | ".join(n)) for e, n in names.items()])
    write("players.tsv", ("emulator", "list", "systems", "accepts", "refuses"), rows)
    found = android(fetch(cache, "es-find-android.xml"), fetch(cache, "es-systems-android.xml"))
    write("android-players.tsv", ("system", "label", "package", "activity", "access"), found)


if __name__ == "__main__":
    main(sys.argv[1])
