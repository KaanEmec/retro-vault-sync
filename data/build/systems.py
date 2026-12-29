#!/usr/bin/env python3
"""Builds data/systems.tsv and data/folders/*.tsv from the launchers' own configuration.

Usage, from the repository root: python3 -I data/build/systems.py <cache folder>

The pinned files are fetched with git into the cache folder on the first run. Nothing from them is
executed. Needs Python 3.9, git, and Ruby to read YAML. Three small tables beside this script are kept
by hand: systems.tsv (names), shared.tsv (consoles that use another console's folder) and left-out.tsv
(folders that are not consoles). The script stops when a launcher lists a folder that none of them explains.
"""
import ast, collections, csv, glob, json, os, re, subprocess, sys
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.dirname(HERE)
CACHE = os.path.abspath(sys.argv[1])

# Name: repository, commit, licence, files.
SOURCES = {
    "es-de": ("https://gitlab.com/es-de/emulationstation-de", "6cfa6f8d830fe913e30112e9041d62bb185d4741", "MIT",
              ["/resources/systems/*/es_systems.xml"]),
    "retrodeck": ("https://github.com/RetroDECK/ES-DE", "8cb4a95e5fb5b1878ad5ae327f72519cbe4487dc", "MIT",
                  ["/resources/systems/linux/es_systems.xml"]),
    "emudeck": ("https://github.com/dragoonDorise/EmuDeck", "ad84bdb803a4b02a1804da86aebae2b28a22bca3", "GPL-3.0",
                ["/configs/emulationstation/custom_systems/es_systems.xml"]),
    "emudeck-windows": ("https://github.com/EmuDeck/emudeck-we", "a64e0c3fcdff2b511820d9f77afc2382fdc2ac20", "GPL-3.0",
                        ["/configs/emulationstation/custom_systems/es_systems.xml"]),
    "batocera": ("https://github.com/batocera-linux/batocera.linux", "fe0c55834ab1541c40688d777a5fc2a9c8eb2728", "LGPL-3.0",
                 ["/package/batocera/**/es_systems.yml", "/package/batocera/**/*.emulator.yml",
                  "/package/batocera/**/*.core.yml", "/python-src/batocera-launch/resources/defaults/config.yml",
                  "/python-src/batocera-launch/resources/defaults/config-x86_64.yml"]),
    "knulli": ("https://github.com/knulli-cfw/knulli-linux", "57afa662009641d181f57241bcc480119b131530", "GPL-2.0-or-later",
               ["/package/emulationstation/knulli-es-system/es_systems.yml",
                "/package/system/knulli-configgen/configs/configgen-defaults.yml"]),
    "retrobat": ("https://github.com/RetroBat-Official/retrobat", "fa66f6874a67acdb6f3674cbf60c4496d7f9fe26", "LGPL-3.0, the project as a whole CC BY-NC-SA 4.0",
                 ["/system/templates/emulationstation/es_systems.cfg"]),
    "retropie": ("https://github.com/RetroPie/RetroPie-Setup", "506a49909ffcf5b10219b6abfd7f279740035785", "GPL-3.0",
                 ["/platforms.cfg", "/scriptmodules/libretrocores/*.sh", "/scriptmodules/emulators/*.sh"]),
    "darkos": ("https://github.com/christianhaitian/dArkOS", "03847ff9bfdec0b9224e1f0428a48fff0bd9f047", "per component, no single licence",
               ["/Emulationstation/es_systems.cfg.rk3326", "/Emulationstation/es_systems.cfg.rk3566"]),
    "rocknix": ("https://github.com/ROCKNIX/distribution", "434bb0281d03eecbca42fcb17e7d8da65f0d2fbe", "GPL-2.0",
                ["/config/emulators/*.conf", "/projects/ROCKNIX/packages/virtual/emulators/package.mk"]),
    "amberelec": ("https://github.com/AmberELEC/AmberELEC", "66feb7579b600ed1bd38802b98d5b2521008d8b7", "GPL-2.0-or-later",
                  ["/packages/ui/emulationstation/config/es_systems.cfg"]),
    "emuelec": ("https://github.com/EmuELEC/EmuELEC", "7051dda96e3e0fe2d205efb9f68aa9f9eef277c8", "GPL-2.0-or-later",
                ["/packages/sx05re/emuelec-emulationstation/config/es_systems.json"]),
    "onion": ("https://github.com/OnionUI/Onion", "07505ea58c7bba698d6b9220ff43946a43cac76b", "GPL-3.0",
              ["/static/packages/*/*/*/*/config.json"]),
    "trimui": ("https://github.com/rulerofoz/AnotherStockMix", "a8f7628818df9a8c1e6c265988913b5bf1f2ac21", "none stated",
               ["/Emus/*/config.json", "/Emus/*/*.sh"]),
    "crossmix": ("https://github.com/cizia64/CrossMix-OS", "206d612fdef83972ed54a17de955125d0c0b3528", "GPL-3.0",
                 ["/Emus/*/config.json", "/Emus/*/*.sh"]),
    "spruceos": ("https://github.com/spruceUI/spruceOS", "0b785e136b81d9065521f2924d16f9e6f95c8fcf", "CC BY-NC 4.0",
                 ["/Emu/*/config.json"]),
    "allium": ("https://github.com/goweiwen/Allium", "a82a8a722792e140c4dfbb4b1864a23c95949e81", "MIT",
               ["/static/.allium/config/consoles.toml"]),
    "koriki": ("https://github.com/Rparadise-Team/Koriki", "ede9c3bcefb10c791624ee8d6c612f28c4a8e983", "none stated",
               ["/base/App/SectionsSelector/sections/default/section_groups/*.ini"]),
    "minui": ("https://github.com/shauninman/MinUI", "dbf89435a5179788418ff3573042cf9c7e75d9e0", "none stated",
              ["/skeleton/**/*.pak/launch.sh"]),
    "nextui": ("https://github.com/LoveRetro/NextUI", "b6ec1343c0a2636ddaf2502fde52cff237c67377", "PolyForm Noncommercial 1.0.0",
               ["/skeleton/**/*.pak/launch.sh"]),
    "myminui": ("https://github.com/Turro75/MyMinUI", "2d73a4662cd5d07bbd1127a62394106b1f141de9", "none stated",
                ["/skeleton/**/*.pak/launch.sh"]),
    "pakui": ("https://github.com/tenlevels/PakUI", "52dc699f28fefa1489ddf9c9a7addd2163633271", "empty licence file",
              ["/Emus/*/*.pak/launch.sh"]),
    "muos": ("https://github.com/MustardOS/mustardos.github.io", "e094162355f44cb3f6e58737eaa60304ea1a71e0", "MIT",
             ["/_data/core_manifest/core.json"]),
    "anbernic-stock": ("https://github.com/cbepx-me/Anbernic-H700-RG-xx-StockOS-Modification",
                       "9511ace9e40a6aea4d4cbf2d6a4215c3541ac2f4", "none stated", ["/Tiny-scraper/tiny_scraper/systems.py"]),
    "garlicos": ("https://github.com/prosthetichead/GarlicPress", "8b6f77811822993d060e4c2812c4b2f4946eef33", "MIT",
                 ["/models/Models.cs"]),
    "libretro-database": ("https://github.com/libretro/libretro-database", "ebd053693daaf0b355afad39ef9a0d4d0c892f2f", "CC BY-SA 4.0", []),
}


# One folder a launcher knows. `names` are all folder names it accepts for it; an empty `folder` means
# that the launcher prefers none of them. `emulators` are all choices a person has, where a game can have its own.
Entry = collections.namedtuple("Entry", "folder names extensions emulator artwork catalogue emulators", defaults=["", "", "", "", []])
problems = []


# --- Reading helpers

def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True, encoding="utf-8").stdout

def fetch(name):
    url, commit, _, files = SOURCES[name]
    folder = os.path.join(CACHE, name)
    if not os.path.isdir(folder):
        git("init", "-q", folder)
        git("-C", folder, "remote", "add", "origin", url)
        git("-C", folder, "sparse-checkout", "set", "--no-cone", *(files or ["/none"]))
        git("-C", folder, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
        git("-C", folder, "checkout", "-q", commit)
    return folder

def paths(source, pattern):
    return sorted(glob.glob(os.path.join(fetch(source), pattern), recursive=True))

def read(path):
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        return f.read()

def xml(path):
    """Without comments: some hold "--", which launchers accept and Python doesn't."""
    return ET.fromstring(re.sub(r"<!--.*?-->", "", read(path), flags=re.S).encode())

def table(name):
    with open(os.path.join(HERE, name), encoding="utf-8") as f:
        return list(csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE))

def lenient_json(path):
    """Shipped config files may have trailing commas and raw tabs."""
    return json.loads(re.sub(r",(\s*[}\]])", r"\1", read(path)), strict=False)

def yaml_files(files):
    code = ("require 'yaml'; require 'json'; h = {}; ARGV.each { |f| h[f] = YAML.safe_load(File.read(f), "
            "permitted_classes: [Date, Symbol], aliases: true) }; puts JSON.dump(h)")
    return json.loads(subprocess.run(["ruby", "-rdate", "-e", code, "--", *files], check=True, capture_output=True).stdout)

def extensions(items, exact=False):
    """Launchers that compare case keep their literal list. The others get one lower-case entry each."""
    items = ["." + str(i).strip().lstrip(".") for i in items if str(i).strip(". ")]
    return " ".join(dict.fromkeys(items if exact else sorted(i.lower() for i in items)))

def emulator(name, core=""):
    return f"{name}/{core}" if core and core != name else name or ""

def core_in(script):
    """The emulator a launch script starts: a libretro core, or EMU_EXE in the MinUI family."""
    lines = [l for l in read(script).splitlines() if not l.lstrip().startswith("#")] if os.path.isfile(script) else []
    found = re.search(r"(\w+)_libretro\.so|^EMU_EXE=(\w+)", "\n".join(lines), re.M)
    return (found[1] or found[2]) if found else ""


# --- One reader per launcher family. Each returns a list of entries.

def es_de(source, file):
    entries = []
    for s in xml(paths(source, file)[0]).iter("system"):
        name = s.findtext("name")
        folder = re.sub(r"%ROMPATH%[/\\]", "", s.findtext("path")).replace("\\", "/")
        labels = [c.get("label") or "" for c in s.findall("command")]
        entries.append(Entry(folder, [folder], extensions((s.findtext("extension") or "").split(), exact=True),
                             labels[0] if labels else "", name if folder != name else "", emulators=labels))
    return entries

def emudeck(source, base):
    """EmuDeck uses ES-DE's list and replaces some consoles with its own."""
    own = es_de(source, "configs/emulationstation/custom_systems/es_systems.xml")
    replaced = {e.artwork or e.folder for e in own}
    return own + [e for e in es_de("es-de", base) if e.folder not in replaced]

def es_systems(source, file, exact=False):
    """es_systems.cfg of the Batocera and ArkOS families. The first emulator is the default if none is marked."""
    entries = []
    for s in xml(paths(source, file)[0]).iter("system"):
        path = re.sub(r"^(~\\\.\.\\roms\\|/storage/roms/|/roms/)", "", (s.findtext("path") or "").strip())
        choices = [(e.get("name"), c.text.strip(), c.get("default")) for e in s.iter("emulator") for c in e.iter("core")]
        choices += [(e.get("name"), "", e.get("default")) for e in s.iter("emulator") if e.find(".//core") is None]
        started = re.search(r"(\w+)_libretro\.so", s.findtext("command") or "")
        default = next((c for c in choices if c[2] == "true"), choices[0] if choices else ("", started[1] if started else ""))
        folder = path.replace("\\", "/").strip("/")
        entries.append(Entry(folder, [folder], extensions((s.findtext("extension") or "").split(), exact),
                             emulator(default[0], default[1]) if default[0] else default[1],
                             emulators=[emulator(name, core) for name, core, _ in choices]))
    return entries

def batocera():
    """es_systems.yml names the consoles; *.emulator.yml and *.core.yml add emulators and file types."""
    catalog = paths("batocera", "package/batocera/**/es_systems.yml")[0]
    files = [f for kind in ("emulator", "core") for f in paths("batocera", f"package/batocera/**/*.{kind}.yml")]
    defaults = paths("batocera", "python-src/batocera-launch/resources/defaults/*.yml")   # general, then x86_64
    docs = yaml_files([catalog, *files, *defaults])

    def resolve(spec, parent):
        if spec is None: return parent
        if isinstance(spec, list): return [str(x) for x in spec]
        base = resolve(spec.get("values"), parent)
        drop = {str(x) for x in spec.get("remove") or []}
        return [x for x in base if x not in drop] + [str(x) for x in spec.get("add") or []]

    def merge(parts, parent):
        """Applies the overlays of one emulator or core in order."""
        systems = {}
        for d in parts:
            parent = resolve(d.get("file_extensions"), parent)
            for s in d.get("systems") or []:
                s = {"name": s} if isinstance(s, str) else s
                systems.setdefault(str(s["name"]), {}).update({k: v for k, v in s.items() if v is not None})
        return parent, systems

    emulators, cores = collections.defaultdict(list), collections.defaultdict(list)
    for f in sorted(files, key=lambda f: os.path.basename(f).count(".")):   # the base file before its overlays
        parts = os.path.basename(f).split(".")
        if parts[-2] == "core": cores[parts[-3], parts[-4]].append(docs[f] or {})
        elif not parts[-3].startswith("_"): emulators[parts[-3]].append(docs[f] or {})
    types, choices, by_emulator = collections.defaultdict(list), collections.defaultdict(list), {}
    def attach(choice, own, systems):
        for name, s in systems.items():
            if s.get("disabled"): continue
            types[name] += resolve(s.get("file_extensions"), own)
            if choice: choices[name].append(choice)
    with_cores = {name for name, _ in cores}
    for name, parts in emulators.items():
        by_emulator[name], systems = merge(parts, [])
        attach("" if name in with_cores else name, by_emulator[name], systems)
    for (name, core), parts in cores.items():
        attach(emulator(name, core), *merge(parts, by_emulator.get(name, [])))

    default = {}
    for f in defaults:
        for name, d in docs[f].items(): default.setdefault(name, {}).update(d)
    return [Entry(s.get("path") or n, [s.get("path") or n], extensions(types.get(n) or s.get("file_extensions") or []),
                  emulator(default.get(n, {}).get("emulator"), default.get(n, {}).get("core")), emulators=choices[n])
            for n, s in docs[catalog].items() if n in types or s.get("force")]

def knulli():
    """KNULLI keeps Batocera's older format with everything in one file."""
    catalog = paths("knulli", "package/emulationstation/knulli-es-system/es_systems.yml")[0]
    defaults = paths("knulli", "package/system/knulli-configgen/configs/configgen-defaults.yml")[0]
    docs = yaml_files([catalog, defaults])
    default = docs[defaults]
    return [Entry(s.get("path") or n, [s.get("path") or n], extensions(s.get("extensions") or []),
                  emulator(default.get(n, {}).get("emulator"), default.get(n, {}).get("core")),
                  emulators=[emulator(name, core) for name, cores in (s.get("emulators") or {}).items() for core in cores or [""]])
            for n, s in docs[catalog].items() if any((s.get("emulators") or {}).values()) or s.get("force")]

def retropie():
    config = dict(re.findall(r'^(\w[\w-]*)="(.*)"', read(paths("retropie", "platforms.cfg")[0]), re.M))
    default = {}   # from the packages of the basic install
    for module in paths("retropie", "scriptmodules/*/*.sh"):
        text = read(module)
        if 'rp_module_section="main"' not in text: continue
        core = re.search(r'rp_module_id="(.+?)"', text)[1]
        for system in re.findall(r'addEmulator "?(?:1|\$def)"? "\$md_id" "([\w-]+)"', text): default.setdefault(system, core)
    entries = []
    for name in sorted(k[:-len("_fullname")] for k in config if k.endswith("_fullname")):
        types = config.get(name + "_exts", "").split()
        entries.append(Entry(name, [name], extensions([x for t in types for x in (t, t.upper())], exact=True), default.get(name, "")))
    return entries

def rocknix():
    recipe = read(paths("rocknix", "projects/ROCKNIX/packages/virtual/emulators/package.mk")[0])
    default = collections.defaultdict(list)   # several when it depends on the device
    for system, name, core in re.findall(r"^\s*add_emu_core (\S+) (\S+) (\S+) true", recipe, re.M):
        if emulator(name, core) not in default[system]: default[system].append(emulator(name, core))
    entries = []
    for f in paths("rocknix", "config/emulators/*.conf"):
        s = dict(re.findall(r'^(\w+)="(.*)"', read(f), re.M))
        folder = s["SYSTEM_PATH"].replace("/storage/roms/", "") if "SYSTEM_PATH" in s else ""
        if folder and "SYSTEM_NAME" in s:
            entries.append(Entry(folder, [folder], extensions(s.get("SYSTEM_EXTENSION", "").split()), " or ".join(default[s["SYSTEM_NAME"]])))
    return entries

def emuelec():
    entries = []
    for s in lenient_json(paths("emuelec", "packages/**/es_systems.json")[0])["systems"]:
        folder = s["path"].replace("/storage/roms/", "").strip("/")
        choices = [(e["name"], c["name"], c.get("default")) for e in s.get("emulators", []) for c in e.get("cores", [{"name": ""}])]
        default = next((c for c in choices if c[2]), choices[0] if choices else ("", ""))
        entries.append(Entry(folder, [folder], extensions(s.get("extensions", [])), emulator(default[0], default[1])))
    return entries

def onion(packages=("Emu", "RApp")):
    """The package name ends in the emulator: "Atari - 2600 (Stella 2014)". RApp holds the optional ones."""
    entries = {}
    for kind in packages:
        for f in paths("onion", f"static/packages/{kind}/*/*/*/config.json"):
            c = lenient_json(f)
            folder = c["rompath"].split("Roms/")[1]
            art = c.get("imgpath", "").split("Roms/")[-1].replace("/Imgs", "")
            entries.setdefault(folder, Entry(folder, [folder], extensions((c.get("extlist") or "").split("|")),
                                             re.search(r"\(([^()]+)\)$|$", f.split(os.sep)[-4])[1] or "", art if art != folder else ""))
    return list(entries.values())

def miyoo_stock():
    """Miyoo publishes no list. Onion's built-in consoles come from it, so only their folder names are used."""
    return [Entry(e.folder, e.names) for e in onion(["Emu"]) if "/" not in e.folder]

def trimui(source):
    entries = []
    for f in paths(source, "Emus/*/config.json"):
        c = lenient_json(f)
        if not c.get("rompath", "").startswith("../../Roms/"): continue   # CrossMix's own menus
        folder, art = c["rompath"].split("Roms/")[1], c["imgpath"].split("Imgs/")[1]
        here = os.path.dirname(f)
        menu = [i for i in c.get("launchlist") or [] if i["launch"] and not i["name"].startswith("-")]   # "---" is a divider
        default = (core_in(os.path.join(here, menu[0]["launch"])) or menu[0]["name"]) if menu else core_in(os.path.join(here, "launch.sh"))
        entries.append(Entry(folder, [folder], extensions((c.get("extlist") or "").split("|")), default, art if art != folder else ""))
    return entries

def spruceos():
    """The folder is the config's own name, but WonderSwan Color uses WS (rom_utils.py in PyUI)."""
    entries = []
    for f in paths("spruceos", "Emu/*/config.json"):
        c, name = lenient_json(f), f.split(os.sep)[-2]
        if name.startswith("-"): continue   # a template
        folder = {"WSC": "WS", "PORTS": "ports"}.get(name, name)
        entries.append(Entry(folder, [folder, *c.get("alternativeFolderNames", [])], extensions(c.get("extlist", "").split("|")),
                             c.get("default_emulator", "")))
    return entries

def allium():
    """Allium shows every file, so it has no list of file types."""
    entries = []
    for block in read(paths("allium", "static/.allium/config/consoles.toml")[0]).split("[[consoles]]")[1:]:
        lists = {k: ast.literal_eval(v) for k, v in re.findall(r"^(patterns|cores)\s*=\s*(\[.*?\])", block, re.M | re.S)}
        if "patterns" in lists: entries.append(Entry(lists["patterns"][0], lists["patterns"], "", lists.get("cores", [""])[0]))
    return entries

def koriki():
    entries = []
    for f in paths("koriki", "base/App/SectionsSelector/sections/default/section_groups/*.ini"):
        for block in re.split(r"^\[", read(f), flags=re.M)[2:]:
            keys = dict(re.findall(r"^(\w+) *= *(.*?)\s*$", block, re.M))
            folders = [d.strip().strip("/").split("Roms/")[-1] for d in keys.get("romDirs", "").split(",") if "Roms/" in d]
            if folders:
                core = os.path.basename(keys.get("execs", "").split(",")[0]).replace("_libretro", "")
                entries.append(Entry(folders[0], folders, extensions(keys.get("romExts", "").split(",")), core))
    return entries

def minui(source):
    """Folders are "Name (TAG)" and only the tag counts. Emulators without a prepared folder get the console's name."""
    folders, entries = {}, []
    for f in git("-C", fetch(source), "ls-tree", "-r", "-z", "--name-only", "HEAD").split("\0"):
        if m := re.search(r"(?:^|/)Roms/([^/.][^/]*\((\w[\w-]*)\))/", f): folders[m[2]] = m[1]
    scripts = {os.path.basename(os.path.dirname(f))[:-4]: f for f in paths(source, "**/*.pak/launch.sh") if "/Emus/" in f}
    for tag in sorted(set(scripts) | set(folders)):
        console = resolve(source, tag)
        folder = folders.get(tag) or f"{NAMES[console[0]]['name'] if console else tag} ({tag})"
        entries.append(Entry(folder, [folder], "", core_in(scripts.get(tag, ""))))
    return entries

def muos():
    """Any alias works as a folder name. The artwork folder has its own name."""
    return [Entry("", [n.lower() for n in m["friendly"]], "", m["default"], "", m["catalogue"])
            for m in json.loads(read(paths("muos", "_data/core_manifest/core.json")[0])).values()]

def anbernic():
    """Folders known to a scraper for this firmware. Its file types are not the firmware's, so they are left out."""
    text = read(paths("anbernic-stock", "Tiny-scraper/tiny_scraper/systems.py")[0])
    systems = next(ast.literal_eval(n.value) for n in ast.parse(text).body if isinstance(n, ast.Assign) and n.targets[0].id == "systems")
    return [Entry(s["name"], [s["name"]]) for s in systems]

def garlicos():
    """Arcade labels name the set version: "Arcade (Mame 2003+)"."""
    text = read(paths("garlicos", "models/Models.cs")[0])
    return [Entry(folder, [folder], "", (re.search(r"^Arcade \((.+)\)$|$", label)[1] or ""))
            for label, folder in re.findall(r'new GarlicSystem\("([^"]*)",\s*"([^"]*)"', text)]


# --- Which console a folder belongs to

def tag(name):
    """MinUI's "Super Nintendo (SFC)" means SFC, and EmuDeck's wiiu/roms means wiiu."""
    m = re.search(r"\(([^()]*)\)$", name)
    return (m[1] if m else name.split("/")[0]).lower()

NAMES = {row["id"]: row for row in table("systems.tsv")}
LEFT_OUT = {n.strip().lower(): row["reason"] for row in table("left-out.tsv") for n in row["folders"].split(",")}
SHARED = table("shared.tsv")
OWNER = collections.defaultdict(list)   # folder name: consoles
for row in NAMES.values():
    for n in [row["id"], *filter(None, row["aliases"].split(","))]: OWNER[n].append(row["id"])
# Folder names that mean different consoles on different launchers.
AMBIGUOUS = {
    "ngc": {"ngpc": "crossmix allium"},   # elsewhere people use it for GameCube
    "pico": {"segapico": "batocera knulli arkos darkos emuelec",
             "pico8": "onion miyoo-stock crossmix allium koriki anbernic-stock garlicos muos"},
}

def resolve(target, name):
    n = tag(name)
    if n in AMBIGUOUS: return [console for console, targets in AMBIGUOUS[n].items() if target in targets.split()]
    return OWNER.get(n, [])

def preference(entry, name, console):
    """The launcher's own choice first, then the console's id, then its aliases in the order of systems.tsv."""
    order = [console, *NAMES[console]["aliases"].split(",")]
    return (name != entry.folder, order.index(tag(name)) if tag(name) in order else len(order), entry.names.index(name))

ARCADE_SETS = [   # as the libretro cores are called
    (r"mame.?2000|mame4all", "mame2000"), (r"mame.?2003.?(\+|plus)|mame078.?plus", "mame2003_plus"), (r"mame.?2003", "mame2003"),
    (r"mame.?2010", "mame2010"), (r"mame.?2015", "mame2015"), (r"mame.?2016", "mame2016"), (r"hbmame", "hbmame"),
    (r"fb ?alpha ?2012|fba2012|finalburn 2012", "fbalpha2012"), (r"fb ?neo|final ?burn ?neo", "fbneo"),
    (r"advancemame|advmame", ""), (r"\bmame", "mame")]

def arcade_set(console, default):
    database = NAMES[console]["libretro_db"]
    if "MAME" not in database and "FBNeo" not in database: return ""
    return next((name for pattern, name in ARCADE_SETS if re.search(pattern, default, re.I)), "")

def folder_table(target, entries):
    """One row per console. Other accepted folders of the console go into `also`."""
    found, also = {}, collections.defaultdict(list)
    for entry in entries:
        if not entry.names[0] or entry.names[0][0] in "/~": continue   # no folder, or one outside the games folder
        mine = [(n, resolve(target, n)) for n in entry.names]
        if not any(consoles for _, consoles in mine):
            if not any(tag(n) in LEFT_OUT for n in entry.names): problems.append(f"{target}: {entry.names}")
            continue
        main = next(consoles[0] for _, consoles in mine if consoles)
        for name, consoles in mine:
            for console in consoles or [main]:
                also[console].append(name)
                if consoles: found.setdefault(console, []).append((preference(entry, name, console), name, entry))
    rows = {}
    for console, choices in found.items():
        _, name, entry = min(choices, key=lambda c: c[0])
        rows[console] = dict(folder=name, extensions=entry.extensions, default_emulator=entry.emulator, artwork=entry.artwork,
                             catalogue=entry.catalogue, emulators=" | ".join(dict.fromkeys(e for e in entry.emulators if e)), note="")
    for rule in SHARED:
        named = target in rule["sets"].split()
        if rule["system"] in rows and not named or rule["sets"] != "*" and not named: continue
        host = next((h for h in rule["shares"].split() if h in rows and not rows[h]["note"]), None)
        if host: rows[rule["system"]] = {**rows[host], "note": rule["note"]}
    for console, row in rows.items():
        row["also"] = ",".join(dict.fromkeys(n for n in also[console] if n.lower() != row["folder"].lower()))
        row["arcade_set"] = arcade_set(console, row["default_emulator"])
    return rows


# --- Everything together

FOLDER_SETS = {
    "es-de-windows": lambda: es_de("es-de", "resources/systems/windows/es_systems.xml"),
    "es-de-macos": lambda: es_de("es-de", "resources/systems/macos/es_systems.xml"),
    "es-de-linux": lambda: es_de("es-de", "resources/systems/linux/es_systems.xml"),
    "es-de-android": lambda: es_de("es-de", "resources/systems/android/es_systems.xml"),
    "emudeck": lambda: emudeck("emudeck", "resources/systems/linux/es_systems.xml"),
    "emudeck-windows": lambda: emudeck("emudeck-windows", "resources/systems/windows/es_systems.xml"),
    "retrodeck": lambda: es_de("retrodeck", "resources/systems/linux/es_systems.xml"),
    "batocera": batocera,
    "knulli": knulli,
    "retrobat": lambda: es_systems("retrobat", "system/templates/emulationstation/es_systems.cfg"),
    "retropie": retropie,
    "arkos": lambda: es_systems("darkos", "Emulationstation/es_systems.cfg.rk3326", exact=True),
    "darkos": lambda: es_systems("darkos", "Emulationstation/es_systems.cfg.rk3566", exact=True),
    "rocknix": rocknix,
    "amberelec": lambda: es_systems("amberelec", "packages/ui/emulationstation/config/es_systems.cfg"),
    "emuelec": emuelec,
    "onion": onion,
    "miyoo-stock": miyoo_stock,
    "trimui": lambda: trimui("trimui"),
    "crossmix": lambda: trimui("crossmix"),
    "minui": lambda: minui("minui"),
    "nextui": lambda: minui("nextui"),
    "myminui": lambda: minui("myminui"),
    "pakui": lambda: minui("pakui"),
    "spruceos": spruceos,
    "allium": allium,
    "koriki": koriki,
    "anbernic-stock": anbernic,
    "garlicos": garlicos,
    "muos": muos,
}
COLUMNS = ["system", "folder", "also", "extensions", "default_emulator", "arcade_set", "artwork", "catalogue", "note", "emulators"]

def write(path, header, rows):
    with open(os.path.join(DATA, path), "w", encoding="utf-8", newline="") as f:
        for row in [header, *rows]: f.write("\t".join(row) + "\n")

def write_sources():
    """Replaces this script's section and leaves the others alone."""
    path = os.path.join(DATA, "SOURCES.md")
    old = re.sub(r"\n## Consoles and folders\n.*?(?=\n## |\Z)", "", read(path) if os.path.isfile(path) else "# Data sources\n", flags=re.S)
    rows = "".join(f"| {name} | {url} | {commit} | {licence} |\n" for name, (url, commit, licence, _) in SOURCES.items())
    with open(path, "w", encoding="utf-8") as f:
        f.write(old + f"""
## Consoles and folders

`systems.tsv` and `folders/*.tsv` are built by `build/systems.py` from the files below. Only facts are taken: folder names, file types and emulator names. The names of consoles, the rules for shared folders and the list of folders left out are our own, in `build/`.

Miyoo publishes no list for its stock system, so `miyoo-stock` uses the consoles built into Onion, which replaced that system. ArkOS published its last lists in 2020, so `arkos` uses dArkOS for the same devices, by the same author.

| Source | Repository | Commit | Licence |
| --- | --- | --- | --- |
{rows}""")

def main():
    known = {os.path.basename(f)[:-4] for f in git("-C", fetch("libretro-database"), "ls-tree", "--name-only", "HEAD", "rdb/").splitlines()}
    for row in NAMES.values():
        for database in filter(None, row["libretro_db"].split("; ")):
            if database not in known: problems.append(f"systems.tsv: {row['id']}: no RetroArch database {database!r}")
    tables, aliases, supported = {}, collections.defaultdict(set), set()
    for target, entries in FOLDER_SETS.items():
        entries = entries()
        rows = tables[target] = folder_table(target, entries)
        print(f"{target:16} {len(entries):4} in the original list {len(rows):4} consoles")
        for console, row in rows.items():
            supported.add(console)
            if not row["note"]:
                for name in [row["folder"], *row["also"].split(",")]: aliases[tag(name)].add(console)
    problems.extend(f"systems.tsv: no target supports {i}" for i in NAMES if i not in supported)
    if problems: sys.exit("\n".join(problems))

    # RetroArch and plain folders have no names of their own, so they get the ids.
    tables["vault"] = {i: {**dict.fromkeys(COLUMNS, ""), "folder": i} for i in NAMES}
    for target, rows in tables.items():
        write(f"folders/{target}.tsv", COLUMNS, [[console if c == "system" else row[c] for c in COLUMNS] for console, row in sorted(rows.items())])
    rows = []
    for console, row in sorted(NAMES.items()):
        mine = row["aliases"].split(",") + sorted(n for n, owners in aliases.items() if owners == {console})
        row["aliases"] = ",".join(dict.fromkeys(n for n in mine if n and n != console))
        rows.append([row[c] for c in ("id", "name", "mark", "libretro_db", "aliases")])
    write("systems.tsv", ["id", "name", "mark", "libretro_db", "aliases"], rows)
    write_sources()

main()
