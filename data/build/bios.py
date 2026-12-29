#!/usr/bin/env python3
"""Builds data/bios.tsv from the projects' own lists: names, sizes and hashes only.

Usage, from the repository root: python3 -I data/build/bios.py <cache folder>
Missing inputs are downloaded into the cache folder at the pinned commits below.
Nothing downloaded is executed: the Python lists are read as literals.
"""
import ast, collections, csv, io, json, os, re, sys, tarfile, urllib.request
import xml.etree.ElementTree as ET

GH = "https://raw.githubusercontent.com"
INPUTS = {
    "core-info.tar.gz": "https://codeload.github.com/libretro/libretro-core-info/tar.gz/949b1ff",
    "System.dat": f"{GH}/libretro/libretro-database/ebd0536/dat/System.dat",
    "batocera-systems": f"{GH}/batocera-linux/batocera.linux/fe0c558/package/batocera/core/batocera-scripts/scripts/batocera-systems",
    "knulli-systems": f"{GH}/knulli-cfw/knulli-linux/57afa66/package/system/knulli-scripts/scripts/knulli-systems",
    "retrobat-systems.json": f"{GH}/RetroBat-Official/emulatorlauncher/38e8e8f/batocera-systems/Resources/batocera-systems.json",
    "es_bios.xml": "https://gitlab.com/recalbox/recalbox/-/raw/2e81609/board/recalbox/fsoverlay/recalbox/share_init/system/.emulationstation/es_bios.xml",
}
HEADER = ["list", "system", "emulators", "level", "group", "mode", "region", "path", "member",
          "md5", "sha1", "crc32", "size"]

# Names that other projects use for a system of ours.
SYSTEMS = {"genesis": "megadrive", "megacd": "segacd", "tg16": "pcengine", "turbografx16": "pcengine",
           "tg-cd": "pcenginecd", "famicom": "nes", "sfc": "snes", "gamecube": "gc", "3ds": "n3ds",
           "pcecd": "pcenginecd", "amigacdtv": "cdtv", "jaguarcd": "atarijaguarcd", "64dd": "n64dd", "jaguar": "atarijaguar", "lynx": "atarilynx",
           # Only Mega Drive games with CD sound ask for the Sega CD BIOS.
           "megadrive-msu": "segacd", "msu-md": "segacd"}

# libretro database names that several of our systems share.
DATABASES = {"Commodore - Amiga": "amiga", "MAME": "arcade", "FBNeo - Arcade Games": "arcade"}

# A core lists files for every machine it emulates. These names belong to one of them.
FILE_SYSTEMS = [
    (r"bios_CD_[EUJ]\.bin", "segacd"), (r"(bios_MD|sk|sk2chip|areplay|ggenie)\.bin", "megadrive"),
    (r"bios_[EUJ]\.sms", "mastersystem"), (r"bios\.gg", "gamegear"),
    (r"syscard\d\.pce|gexpress\.pce", "pcenginecd"), (r"disksys\.rom", "fds"),
    (r"nes\.pal|gamegenie\.nes", "nes"), (r"gb_bios\.bin|sgb_bios\.bin", "gb"),
    (r"gbc_bios\.bin", "gbc"), (r"gba_bios\.bin", "gba"), (r"IPL\.n64|64DD_IPL\.bin", "n64dd"),
    (r"dc_(boot|flash)\.bin", "dreamcast"), (r"naomi2\.zip", "naomi2"), (r"awbios\.zip", "atomiswave"),
    (r"(naomi|hod2bios|f355dlx|f355bios|airlbios)\.zip", "naomi"),
    (r"neocdz?\.zip|neocd.*\.(rom|bin)|.*-sp1\.bin", "neogeocd"), (r"neogeo\.zip", "neogeo"),
    (r"coleco\.zip", "colecovision"), (r"fdsbios\.zip", "fds"), (r"msx\.zip", "msx"),
    (r"ngp\.zip", "ngp"), (r"spec(trum|128|1282a)\.zip", "zxspectrum"), (r"channelf\.zip", "channelf"),
]

# Distributions list an add-on's BIOS under the cartridge console. A cartridge must not ask for it.
ADD_ONS = [("megadrive", r"bios_CD_[EUJ]\.bin", "segacd"), ("pcengine", r"syscard\d\.pce", "pcenginecd"),
           ("nes", r"disksys\.rom", "fds")]

REGIONS = [(r"scph5500\.bin|sega_101\.bin|bios_CD_J\.bin|GC/JAP/.*", "jp"),
           (r"scph5501\.bin|bios_CD_U\.bin|GC/USA/.*", "us"),
           (r"scph5502\.bin|bios_CD_E\.bin|GC/EUR/.*", "eu"),
           (r"mpr-17933\.bin", "us eu")]

# What the guides say beyond a core's own "optional" flag: (core, file, level, group, mode).
# A group is a set of alternatives: one of them is enough.
RULES = [
    (r"mednafen_psx(_hw)?", r"scph550\d\.bin", "required", "boot", ""),
    (r"swanstation", r"scph550\d\.bin", "optional", "boot", ""),
    (r"mednafen_saturn", r"sega_101\.bin|mpr-17933\.bin", "required", "boot", ""),
    (r"mednafen_saturn", r"mpr-1(8811|9367)-mx\.ic1|stvbios\.zip", "optional", None, "one-game"),
    (r"genesis_plus_gx.*|picodrive", r"bios_CD_[EUJ]\.bin", "required", "boot", ""),
    (r"fceumm|mesen|nestopia", r"disksys\.rom", "required", None, ""),
    (r"mupen64plus.*", r"IPL\.n64", "required", None, ""),
    (r"mednafen_(pce|pce_fast|supergrafx)", r"syscard3\.pce", "required", None, ""),
    (r"flycast.*", r"(naomi|naomi2|awbios)\.zip", "required", None, ""),
    (r"opera", r"(panafz(1|10)(j|e-anvil)?(-norsa)?|goldstar|sanyotry)\.bin", "required", "boot", ""),
    (r"melonds.*", r"dsi_.*\.bin", "required", None, "dsi"),
    (r".*", r"gamegenie\.nes", "optional", None, "addon"),
    (r".*", r"sgb_bios\.bin", "optional", None, "sgb"),
    # The guide says required and the core says optional: not established.
    (r"handy", r"lynxboot\.img", "unstated", None, ""),
]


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


def known_systems():
    with open("data/systems.tsv", encoding="utf-8") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    by_database = {}
    for r in rows:
        for db in filter(None, (r["libretro_db"] or "").split("; ")):
            system = SYSTEMS.get(r["id"], r["id"])
            by_database.setdefault(db, system)
    by_database.update(DATABASES)
    return by_database


def region_of(path):
    for pattern, region in REGIONS:
        if re.search(rf"(^|/)({pattern})$", path):
            return region
    return ""


def place(path):
    """Relative to the target's BIOS folder. A leading slash means: from the target's root."""
    path = path.strip().replace("\\", "/")
    if path.startswith("bios/"):
        return path[5:]
    if path.startswith("/recalbox/share/"):
        return path[len("/recalbox/share"):]
    if path.startswith(("roms/", "saves/", "emulators/")):
        return "/" + path
    return path


def md5s(value):
    return " ".join(dict.fromkeys(re.findall(r"[0-9a-f]{32}", str(value or "").lower())))


class Table:
    def __init__(self, system_dat):
        self.rows, self.by_md5, self.by_path = [], {}, collections.defaultdict(list)
        pattern = r'rom \( name ("[^"]+"|\S+) size (\d+) crc (\w+) md5 (\w+) sha1 (\w+)'
        for name, size, crc, md5, sha1 in re.findall(pattern, system_dat):
            info = (sha1.lower(), crc.lower(), size)
            self.by_md5[md5.lower()] = info
            self.by_path[name.strip('"')].append(md5.lower())

    def add(self, list_, system, emulators, level, path, md5="", group=None, mode="", member=""):
        if not system or not path or ".." in path.split("/"):
            return
        path = place(path)
        for console, files, add_on in ADD_ONS:
            if system == console and re.fullmatch(files, os.path.basename(path)):
                system = add_on
        md5 = md5s(md5)
        # A member's hash says nothing about the archive around it.
        hit = self.by_md5.get(md5) if not member else None
        self.rows.append([list_, system, emulators, level, group or os.path.basename(path), mode,
                          region_of(path), path, member, md5, *(hit or ("", "", ""))])


def add_cores(table, archive):
    databases = known_systems()
    skipped = collections.Counter()
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        members = sorted((m for m in tar.getmembers() if m.name.endswith("_libretro.info") and m.isfile()),
                         key=lambda m: m.name)
        for member in members:
            core = os.path.basename(member.name)[:-len("_libretro.info")]
            if core.startswith("00_"):
                continue
            pairs = re.findall(r'^(\w+)\s*=\s*"(.*)"', tar.extractfile(member).read().decode("utf-8", "replace"), re.M)
            info = dict(pairs)
            notes = "|".join(v for k, v in pairs if k == "notes")
            systems = list(dict.fromkeys(databases[d] for d in info.get("database", "").split("|") if d in databases))
            n = 0
            while f"firmware{n}_path" in info:
                add_core_file(table, core, systems, info, notes, n, skipped)
                n += 1
    print("core files without a system:", dict(skipped), file=sys.stderr)


def add_core_file(table, core, systems, info, notes, n, skipped):
    path = info[f"firmware{n}_path"]
    name = os.path.basename(path)
    found = re.search(re.escape(name) + r"\s*\(md5\):?\s*([0-9a-fA-F]{32})", notes, re.I)
    md5 = found[1] if found else " ".join(table.by_path.get(path, []))
    level = "optional" if info.get(f"firmware{n}_opt") == "true" else "required"
    group, mode = None, ""
    for cores, files, rule_level, rule_group, rule_mode in RULES:
        if re.fullmatch(cores, core) and re.fullmatch(files, name):
            level, group, mode = rule_level, rule_group, rule_mode
            break
    system = next((s for pattern, s in FILE_SYSTEMS if re.fullmatch(pattern, name)), None)
    for system in [system] if system else systems:
        table.add("emulator", system, f"libretro/{core}", level, path, md5, group, mode)
    if not system and not systems:
        skipped[core] += 1


def add_standalone(table):
    """Standalone emulators that need a BIOS but let the person pick any file name."""
    ps1 = [(n, table.by_path.get(n, [])) for n in
           ("scph5500.bin", "scph5501.bin", "scph5502.bin", "ps1_rom.bin", "psxonpsp660.bin")]
    for name, hashes in ps1:
        table.add("emulator", "psx", "duckstation", "required", name, " ".join(hashes), "boot")
    # LRPS2 names a folder. The files known by hash are the alternatives for it and for PCSX2.
    for name in sorted(n for n in table.by_path if n.startswith("pcsx2/bios/")):
        for md5 in table.by_path[name]:
            table.add("emulator", "ps2", "libretro/pcsx2", "required", name, md5, "boot")
            table.add("emulator", "ps2", "pcsx2", "required", os.path.basename(name), md5, "boot")
    table.rows = [r for r in table.rows if r[7] != "pcsx2/bios"]


def python_list(source):
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "systems":
            return ast.literal_eval(node.value)
    raise SystemExit("no `systems` list in a BIOS script")


def add_bat_family(table, list_, data):
    for system, value in data.items():
        for bios in value.get("biosFiles", []):
            level = {True: "optional", False: "required"}.get(bios.get("optional"), "unstated")
            emulator = f"{bios['emulator']}/{bios['core']}" if bios.get("core") else bios.get("emulator", "")
            table.add(list_, SYSTEMS.get(system, system), emulator, level, bios["file"], bios.get("md5"),
                      member=bios.get("zippedFile", ""))


def add_recalbox(table, source):
    # Recalbox drops the underscores from some core names.
    cores = {e.replace("_", ""): e for r in table.rows for e in r[2].split() if e.startswith("libretro/")}
    for system in ET.fromstring(source).iter("system"):
        platform = system.get("platform")
        for bios in system.iter("bios"):
            listed = filter(None, re.sub(r"/\s+", "/", bios.get("core") or "").split(","))
            emulators = " ".join(cores.get(e.replace("_", ""), e) for e in listed)
            level = "optional" if bios.get("mandatory") == "false" else "required"
            for path in bios.get("path").split("|"):
                for name in platform.split(","):
                    table.add("recalbox", SYSTEMS.get(name, name), emulators, level, path, bios.get("md5"))


def main(cache):
    os.makedirs(cache, exist_ok=True)
    text = lambda name: fetch(cache, name).decode("utf-8-sig", "replace")
    table = Table(text("System.dat"))
    add_cores(table, fetch(cache, "core-info.tar.gz"))
    add_standalone(table)
    add_bat_family(table, "batocera", python_list(text("batocera-systems")))
    add_bat_family(table, "knulli", python_list(text("knulli-systems")))
    add_bat_family(table, "retrobat", json.loads(text("retrobat-systems.json")))
    add_recalbox(table, fetch(cache, "es_bios.xml"))
    with open("data/bios.tsv", "w", encoding="utf-8", newline="") as out:
        out.write("\t".join(HEADER) + "\n")
        for row in dict.fromkeys(tuple(re.sub(r"[\t\r\n]+", " ", c).strip() for c in r) for r in table.rows):
            out.write("\t".join(row) + "\n")


if __name__ == "__main__":
    main(sys.argv[1])
