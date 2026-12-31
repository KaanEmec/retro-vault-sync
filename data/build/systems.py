#!/usr/bin/env python3
"""Builds data/systems.tsv and data/folders/*.tsv from the launchers' own configuration.

Usage, from the repository root: python3 -I data/build/systems.py <cache folder>

The pinned files are fetched with git into the cache folder on the first run. Nothing from them is
executed. Needs Python 3.9, git, and Ruby to read YAML. The tables beside this script are kept by hand:
systems-sources.tsv (pinned files), systems.tsv (names), shared.tsv (consoles that use another console's
folder), left-out.tsv (folders that are not consoles), defaults.tsv (default emulators that the sources state in
another way, or not at all) and renamed.tsv (folders that had another name). The script stops when a launcher
lists a folder that none of them explains, or a console has neither a default emulator nor a note.
"""
import ast, collections, csv, glob, json, os, re, subprocess, sys, tomllib
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import retropie as retropie_scripts

DATA = os.path.dirname(HERE)
CACHE = os.path.abspath(sys.argv[1])

# One folder a launcher knows. `names` are all folder names it accepts for it; an empty `folder` means
# that the launcher prefers none of them. `emulators` are all choices a person has, where a game can have its own.
# `emulator_note` says why there is no default, or when it differs. `unsupported` says why no game would start.
Entry = collections.namedtuple("Entry", "folder names extensions emulator artwork catalogue emulators emulator_note unsupported",
                               defaults=["", "", "", "", [], "", ""])
problems = []
unclear = set()   # names of an entry for several consoles, where the source doesn't say which one is meant


# --- Reading helpers

def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True, encoding="utf-8").stdout

def fetch(name):
    source = SOURCES[name]
    folder = os.path.join(CACHE, name)
    if not os.path.isdir(folder):
        git("init", "-q", folder)
        git("-C", folder, "remote", "add", "origin", source["repository"])
        git("-C", folder, "sparse-checkout", "set", "--no-cone", *(source["files"].split() or ["/none"]))
        git("-C", folder, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", source["commit"])
        git("-C", folder, "checkout", "-q", source["commit"])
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
    return f"libretro/{found[1] or found[2]}" if found else ""


# --- One reader per launcher family. Each returns a list of entries.

def es_de(source, file):
    entries = []
    for s in xml(paths(source, file)[0]).iter("system"):
        name = s.findtext("name")
        folder = re.sub(r"%ROMPATH%[/\\]", "", s.findtext("path")).replace("\\", "/")
        labels = [c.get("label") or "" for c in s.findall("command")]
        note = "None. ES-DE has only a placeholder." if (s.findtext("command") or "").startswith("PLACEHOLDER") else ""
        entries.append(Entry(folder, [folder], extensions((s.findtext("extension") or "").split(), exact=True),
                             labels[0] if labels else "", name if folder != name else "", emulators=labels, emulator_note=note))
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
        command = s.findtext("command") or ""
        started = re.search(r"(\w+)_libretro\.so", command) or re.search(r"(\w+)\.sh(?: \w+)? %ROM%", command)
        default = next((c for c in choices if c[2] == "true"), choices[0] if choices else ("", started[1] if started else ""))
        folder = path.replace("\\", "/").strip("/")
        entries.append(Entry(folder, [folder], extensions((s.findtext("extension") or "").split(), exact),
                             emulator(default[0], default[1]) if default[0] else default[1],
                             emulators=[emulator(name, core) for name, core, _ in choices]))
    return entries

def first_choice(chosen, choices):
    """What Batocera's and KNULLI's launcher takes: the emulator marked as default, else the first by name."""
    if chosen or not choices: return chosen, ""
    return min(choices), "The first by name, as none is marked as default." if len(set(choices)) > 1 else ""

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
    entries = []
    for n, s in docs[catalog].items():
        folder = s.get("path") or n
        chosen, note = first_choice(emulator(default.get(n, {}).get("emulator"), default.get(n, {}).get("core")), choices[n])
        entries.append(Entry(folder, [folder], extensions(types.get(n) or s.get("file_extensions") or []), chosen,
                             emulators=choices[n], emulator_note=note,
                             unsupported="" if n in types or s.get("force") else "Batocera lists it, but no emulator there plays it."))
    return entries

def knulli():
    """KNULLI keeps Batocera's older format with everything in one file."""
    catalog = paths("knulli", "package/emulationstation/knulli-es-system/es_systems.yml")[0]
    defaults = paths("knulli", "package/system/knulli-configgen/configs/configgen-defaults.yml")[0]
    docs = yaml_files([catalog, defaults])
    default = docs[defaults]
    entries = []
    for n, s in docs[catalog].items():
        folder = s.get("path") or n
        choices = [emulator(name, core) for name, cores in (s.get("emulators") or {}).items() for core in cores or [""]]
        chosen, note = first_choice(emulator(default.get(n, {}).get("emulator"), default.get(n, {}).get("core")), choices)
        entries.append(Entry(folder, [folder], extensions(s.get("extensions") or []), chosen, emulators=choices, emulator_note=note))
    return entries

def retropie():
    config = dict(re.findall(r'^(\w[\w-]*)="(.*)"', read(paths("retropie", "platforms.cfg")[0]), re.M))
    defaults = retropie_scripts.defaults(fetch("retropie"))
    entries = []
    for name in sorted(k[:-len("_fullname")] for k in config if k.endswith("_fullname")):
        types = config.get(name + "_exts", "").split()
        both = extensions([x for t in types for x in (t, t.upper())], exact=True)
        default, note = defaults.get(name, ("", "None. No package of RetroPie plays it."))
        entries.append(Entry(name, [name], both, default, emulator_note=note))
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
            choices = default[s["SYSTEM_NAME"]]
            entries.append(Entry(folder, [folder], extensions(s.get("SYSTEM_EXTENSION", "").split()), " or ".join(choices),
                                 emulator_note="Differs by device." if len(choices) > 1 else ""))
    return entries

def emuelec():
    entries = []
    for s in lenient_json(paths("emuelec", "packages/**/es_systems.json")[0])["systems"]:
        folder = s["path"].replace("/storage/roms/", "").strip("/")
        choices = [(e["name"], c["name"], c.get("default"))
                   for e in s.get("emulators", []) for c in e.get("cores", [{"name": ""}])]
        default = next((c for c in choices if c[2]), choices[0] if choices else ("", ""))
        entries.append(Entry(folder, [folder], extensions(s.get("extensions", [])), emulator(default[0], default[1])))
    return entries

def recalbox():
    """One system.ini per console. The core with the lowest priority starts. `priority.<board>` and
    `[core.N.<board>]` change that on some boards (SystemHolder.py of recalbox-romfs2)."""
    entries = []
    for f in paths("recalbox", "package/recalbox-romfs2/systems/*/system.ini"):
        sections, section = collections.defaultdict(dict), ""
        for line in read(f).splitlines():
            if m := re.match(r"\s*\[([^\]]+)\]", line): section = m[1]
            elif m := re.match(r"\s*([\w.]+)\s*=\s*(.*?)\s*$", line): sections[section][m[1]] = m[2].strip('"')
        folder = sections["system"].get("roms.folder", "").replace("%ROOT%/", "")
        cores = [s for name, s in sections.items() if re.fullmatch(r"core\.\d+", name)]
        best = sorted(cores, key=lambda s: int(s["priority"]))
        boards = any(k.startswith("priority.") for s in cores for k in s) or any(re.fullmatch(r"core\.\d+\.\w+", n) for n in sections)
        entries.append(Entry(folder, [folder], extensions(" ".join(s.get("extensions", "") for s in cores).replace("!", "").split()),
                             emulator(best[0]["emulator"], best[0]["core"]) if best else "",
                             emulators=[emulator(s["emulator"], s["core"]) for s in best],
                             emulator_note="Differs by board." if boards else ""))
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
        default = core_in(os.path.join(here, menu[0]["launch"] if menu else "launch.sh")) or (menu[0]["name"] if menu else "")
        entries.append(Entry(folder, [folder], extensions((c.get("extlist") or "").split("|")), default,
                             art if art != folder else ""))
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

def pakui():
    """Its launch scripts read the core from a shared list."""
    cores = {}
    for block in read(paths("pakui", "Emus/tg5040/core.txt")[0]).split("\n[")[1:]:
        if core := re.search(r"^core1=(\w+?)_libretro", block, re.M): cores[block.split("]")[0]] = f"libretro/{core[1]}"
    cores["THIRTYTWOX"] = cores.pop("THIRTYWOX")   # misspelt in the list
    return [e._replace(emulator=e.emulator or cores.get(e.folder[e.folder.rindex("(") + 1:-1], "")) for e in minui("pakui")]

def cannoli():
    """Folders are plain tags. A console without a core opens in an app on the device."""
    platforms = json.loads(read(paths("cannoli", "app/src/main/assets/platforms.json")[0]))
    core = lambda platform: platform.get("core", "").replace("_libretro", "")
    return [Entry(tag, [tag], "", f"libretro/{core(p)}" if core(p) else "") for tag, p in platforms.items()]

def muos():
    """Any alias works as a folder name. The artwork folder has its own name."""
    def default(m):
        core = m.get("libretro", {}).get(m["default"], {}).get("core", "")
        return f"libretro/{core[:-len('_libretro.so')]}" if core.endswith("_libretro.so") else m["default"]
    return [Entry("", [n.lower() for n in m["friendly"]], "", default(m), "", m["catalogue"])
            for m in json.loads(read(paths("muos", "_data/core_manifest/core.json")[0])).values()]

def anbernic():
    """Folders known to a scraper for this firmware. Its file types are not the firmware's, so they are left out."""
    text = read(paths("anbernic-stock", "Tiny-scraper/tiny_scraper/systems.py")[0])
    systems = next(ast.literal_eval(n.value) for n in ast.parse(text).body
                   if isinstance(n, ast.Assign) and n.targets[0].id == "systems")
    return [Entry(s["name"], [s["name"]]) for s in systems]

def garlicos():
    """Arcade labels name the set version: "Arcade (Mame 2003+)"."""
    text = read(paths("garlicos", "models/Models.cs")[0])
    return [Entry(folder, [folder], "", (re.search(r"^Arcade \((.+)\)$|$", label)[1] or ""))
            for label, folder in re.findall(r'new GarlicSystem\("([^"]*)",\s*"([^"]*)"', text)]

def lemuroid():
    """Lemuroid takes a game's console from the path when the file doesn't tell, and looks there for its own short
    names. Zip files are opened. Other archives aren't."""
    names = dict(re.findall(r'^\s*(\w+)\("(\w+)"\)', read(paths("lemuroid", "**/SystemID.kt")[0]), re.M))
    cores = dict(re.findall(r'^    (\w+)\(\s*"(\w+)"', read(paths("lemuroid", "**/CoreID.kt")[0]), re.M))
    entries = []
    for block in re.split(r"^ +GameSystem\(\n", read(paths("lemuroid", "**/GameSystem.kt")[0]), flags=re.M)[1:]:
        types = re.findall(r"(?:unique|supported)Extensions = listOf\((.*?)\)", block)
        choices = [f"libretro/{cores[c]}" for c in re.findall(r"\bCoreID\.(\w+),", block)]
        folder = names[re.search(r"SystemID\.(\w+)", block)[1]]
        entries.append(Entry(folder, [folder], extensions(re.findall(r'"(\w+)"', " ".join(types)) + ["zip"]), choices[0],
                             emulators=choices))
    return entries

def neostation():
    """It takes several names for each console. Only those that are known here are kept, because the others are
    whole titles, and lower case where it has both, as the other folders have it. Its lists of changed games are no
    consoles."""
    entries = []
    for f in paths("neostation", "assets/systems/*.json"):
        c = lenient_json(f)
        s, folders = c["system"], c["system"].get("folders", [])
        if s["id"] in ("all", "collections", "favorites", "android_games") or s["id"].endswith("-hacks"): continue
        started = [json.dumps(e["platforms"].get("android", "")) for e in c.get("emulators", []) if e.get("default_core")]
        cores = {m[1] for e in started if (m := re.search(r'LIBRETRO \\"(\w+)', e))}
        known = [n for n in folders if resolve("neostation", n)] or folders
        entries.append(Entry("", [n for n in known if n == n.lower()] or known, extensions(s["extensions"]),
                             f"libretro/{cores.pop()}" if len(cores) == 1 else ""))
    return entries

def console_launcher():
    """The short names of its platforms. It has no list of file types that differs by console."""
    index = json.loads(read(paths("console-launcher", "platforms/index.json")[0]))
    return [Entry(p["platformShortname"], [p["platformShortname"]]) for p in index["platformList"]]

# RomM's platforms for a machine, a region or a kind of game that we count to a console with a platform of its own.
ROMM_OTHERS = {"apple", "atmos", "c16", "famicom", "fba", "mame-advmame", "msx2plus", "naomigd", "odyssey", "pc-8000",
               "psp-minis", "sfam"}

def romm():
    """A platform's folder has RomM's own name for it, the slug, or one of the names RomM also takes. Where such a name
    is another console here, as cps1 is one of the names for arcade, that console gets the folder with this name.
    Most of the 500 platforms are none of our consoles."""
    slugs = dict(re.findall(r'^    (\w+) = "([^"]+)"', read(paths("romm", "backend/utils/platform_slugs.py")[0]), re.M))
    aliases = re.findall(r'^    "([^"]+)": UPS\.(\w+),', read(paths("romm", "backend/utils/platform_aliases.py")[0]), re.M)
    main, others = [], {}
    for slug in slugs.values():
        names = [slug, *(name for name, platform in aliases if slugs[platform] == slug and (name not in LEFT_OUT or ("romm", name) in NAMES_OF_ONE))]
        consoles = {name: resolve("romm", name)[0] for name in names if resolve("romm", name)}
        if not consoles or slug in ROMM_OTHERS: continue
        console = consoles.get(slug) or next(iter(consoles.values()))
        main.append((console, Entry(slug, [n for n in names if consoles.get(n, console) == console])))
        for name, other in consoles.items():
            if other != console and (other not in others or name == other): others[other] = Entry(name, [name])
    return [entry for _, entry in main] + [entry for c, entry in others.items() if c not in dict(main)]


# --- Which console a folder belongs to

def tag(name):
    """MinUI's "Super Nintendo (SFC)" means SFC, and EmuDeck's wiiu/roms means wiiu."""
    m = re.search(r"\(([^()]*)\)$", name)
    return (m[1] if m else name.split("/")[0]).lower()

SOURCES = {row["name"]: row for row in table("systems-sources.tsv")}
NAMES = {row["id"]: row for row in table("systems.tsv")}
LEFT_OUT = {n.strip().lower(): row["reason"] for row in table("left-out.tsv") for n in row["folders"].split(",")}
SHARED = table("shared.tsv")
DEFAULTS = table("defaults.tsv")
RENAMED = table("renamed.tsv")
OWNER = collections.defaultdict(list)   # folder name: consoles
for row in NAMES.values():
    for n in [row["id"], *filter(None, row["aliases"].split(","))]: OWNER[n].append(row["id"])
# Folder names that mean different consoles on different launchers.
AMBIGUOUS = {
    "ngc": {"ngpc": "crossmix allium lemuroid", "gc": "romm"},   # elsewhere people use it for GameCube
    "pico": {"segapico": "batocera knulli arkos darkos darkosre emuelec recalbox neostation console-launcher",
             "pico8": "onion miyoo-stock crossmix allium koriki anbernic-stock garlicos muos romm"},
    "browser": {"flash": "romm"},   # elsewhere it may hold anything
    "rpgmaker": {"easyrpg": "neostation console-launcher"},   # elsewhere it can be a newer RPG Maker
}

# Folder names that only launchers without a sign use. In another library they are no hint, so they are no aliases.
OWN_NAMES = {"appleii": "apple2", "elektor": "tvgc", "g7400": "videopacplus", "gcn": "gc", "genesismsu": "megadrive",
             "master": "mastersystem", "namcops2": "namco2x6", "scd": "segacd", "tgcd": "pcenginecd", "vita": "psvita"}
# A name that one launcher alone uses for another console: Cannoli's PC games are Windows games, for GameNative and
# GameHub, and RomM's platform_aliases.py says the same of pc. Elsewhere gzdoom is an engine for one game. NeoStation
# knows sega-pico too, but lists pico first.
NAMES_OF_ONE = {("cannoli", "pc"): "windows", ("romm", "pc"): "windows", ("romm", "gzdoom"): "doom",
                ("romm", "sega-pico"): "segapico"}

def without_a_sign():
    """The tables of launchers that the app never recognises. `systems::recognised_folders` leaves them out too."""
    products = {p["id"] for p in tomllib.loads(read(os.path.join(DATA, "products.toml")))["product"]} | {"folders"}
    rules = [tomllib.loads(read(f)) for f in glob.glob(os.path.join(DATA, "rules/*.toml"))]
    products |= {r["product"] for r in rules if r.get("detect")}
    return {r["folders"] for r in rules} - {r["folders"] for r in rules if r["product"] in products}

WITHOUT_A_SIGN = without_a_sign()

def resolve(target, name):
    n = tag(name)
    if (target, n) in NAMES_OF_ONE: return [NAMES_OF_ONE[target, n]]
    if n in OWN_NAMES and target in WITHOUT_A_SIGN: return [OWN_NAMES[n]]
    if n in AMBIGUOUS: return [console for console, targets in AMBIGUOUS[n].items() if target in targets.split()]
    return OWNER.get(n, [])

def preference(entry, name, console):
    """The launcher's own choice first, then the console's id, then its aliases in the order of systems.tsv."""
    order = [console, *NAMES[console]["aliases"].split(",")]
    return (name != entry.folder, order.index(tag(name)) if tag(name) in order else len(order), entry.names.index(name))

def complete_default(target, console, row):
    """Adds what defaults.tsv says. A console without a default emulator has to say why."""
    for rule in DEFAULTS:
        if row["default_emulator"] or row["emulator_note"]: return
        if rule["system"] in ("*", console) and target in rule["sets"].split():
            row.update(default_emulator=rule["default_emulator"], emulator_note=rule["note"])
    if row["folder"] and not row["default_emulator"] and not row["emulator_note"]:
        problems.append(f"defaults.tsv: {target}: {console} has no default emulator and no note")

ARCADE_SETS = [   # as the libretro cores are called
    (r"mame.?2000|mame4all", "mame2000"), (r"mame.?2003.?(\+|plus)|mame078.?plus", "mame2003_plus"), (r"mame.?2003", "mame2003"),
    (r"mame.?2010", "mame2010"), (r"mame.?2015", "mame2015"), (r"mame.?2016", "mame2016"), (r"hbmame", "hbmame"),
    (r"fb ?alpha ?2012|fba2012|finalburn 2012", "fbalpha2012"), (r"fb ?neo|final ?burn ?neo|fbn_minui", "fbneo"),
    (r"advancemame|advmame", ""), (r"\bmame", "mame")]

def arcade_set(console, default):
    database = NAMES[console]["libretro_db"]
    # Neo Geo games are arcade sets too, but RetroArch has a database of their own for them.
    if "MAME" not in database and "FBNeo" not in database and console != "neogeo": return ""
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
        if any(consoles != [main] for _, consoles in mine if consoles):
            unclear.update(tag(n) for n, consoles in mine if not consoles)
        for name, consoles in mine:
            for console in consoles or [main]:
                also[console].append(name)
                # RomM's reader has matched each folder to a console, also where nobody else uses the name.
                if consoles or target == "romm" and name == entry.folder:
                    found.setdefault(console, []).append((preference(entry, name, console), name, entry))
    rows = {}
    for console, choices in found.items():
        _, name, entry = min(choices, key=lambda c: c[0])
        rows[console] = dict(folder=name, extensions=entry.extensions, default_emulator=entry.emulator, artwork=entry.artwork,
                             catalogue=entry.catalogue, emulators=" | ".join(dict.fromkeys(e for e in entry.emulators if e)), note="",
                             emulator_note=entry.emulator_note)
        if entry.unsupported: rows[console].update(folder="", extensions="", default_emulator="", emulator_note="", note=entry.unsupported)
    for rule in SHARED:
        named = target in rule["sets"].split()
        if rule["system"] in rows and not named or rule["sets"] != "*" and not named: continue
        host = next((h for h in rule["shares"].split() if h in rows and not rows[h]["note"]), None)
        if host: rows[rule["system"]] = {**rows[host], "note": rule["note"]}
    for console, row in rows.items():
        row["also"] = ",".join(dict.fromkeys(n for n in also[console] if n.lower() != row["folder"].lower()))
        row["former"] = ",".join(f"{r['folder']} before {r['before']}" for r in RENAMED if (r["set"], r["system"]) == (target, console))
        complete_default(target, console, row)
        row["arcade_set"] = arcade_set(console, row["default_emulator"])
    return rows


# --- LaunchBox

def launchbox():
    """LaunchBox takes a platform of any name. It knows those in data/launchbox/platforms.tsv, so a console gets
    the first one of its own there, then the one that LaunchBox calls by the console's name or that every target
    gives it, then our name for it."""
    # As in `file_name` of crates/formats/src/launchbox.rs.
    file_name = lambda name: re.sub("_+", "_", re.sub("[<>:\"/\\\\|?*'\x00-\x1f]", "_", name)).strip()
    row = lambda name, note="": {**dict.fromkeys(COLUMNS, ""), "folder": file_name(name), "note": note}
    lines = lambda table: [line.split("\t") for line in read(os.path.join(DATA, f"launchbox/{table}.tsv")).splitlines()[1:]]
    rows, other_names = {}, collections.defaultdict(set)
    for name, console, _ in lines("platforms"):
        if console: rows.setdefault(console, row(name))
    for name, alternate, *_ in lines("alternates"): other_names[alternate].add(name)
    for console in NAMES.keys() - rows.keys():
        names = other_names[NAMES[console]["name"]]
        if len(names) == 1: rows[console] = row(*names, "LaunchBox keeps these games in this platform.")
    for rule in SHARED:
        host = next((h for h in rule["shares"].split() if h in rows and not rows[h]["note"]), None)
        if rule["sets"] == "*" and host and rule["system"] not in rows: rows[rule["system"]] = {**rows[host], "note": rule["note"]}
    return {**{console: row(names["name"]) for console, names in NAMES.items()}, **rows}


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
    "recalbox": recalbox,
    "arkos": lambda: es_systems("darkos", "Emulationstation/es_systems.cfg.rk3326", exact=True),
    "darkos": lambda: es_systems("darkos", "Emulationstation/es_systems.cfg.rk3566", exact=True),
    "darkosre": lambda: es_systems("darkosre", "files/ROOTFS/etc/emulationstation/es_systems.cfg", exact=True),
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
    "pakui": pakui,
    "cannoli": cannoli,
    "spruceos": spruceos,
    "allium": allium,
    "koriki": koriki,
    "anbernic-stock": anbernic,
    "garlicos": garlicos,
    "muos": muos,
    "lemuroid": lemuroid,
    "neostation": neostation,
    "console-launcher": console_launcher,
    "romm": romm,
}
COLUMNS = ["system", "folder", "also", "extensions", "default_emulator", "arcade_set", "artwork", "catalogue", "note", "emulators",
           "emulator_note", "former"]

def write(path, header, rows):
    with open(os.path.join(DATA, path), "w", encoding="utf-8", newline="") as f:
        for row in [header, *rows]: f.write("\t".join(row) + "\n")

def write_sources():
    """Replaces this script's section and leaves the others alone."""
    path = os.path.join(DATA, "SOURCES.md")
    old = re.sub(r"\n## Consoles and folders\n.*?(?=\n## |\Z)", "", read(path), flags=re.S)
    rows = "".join("| {name} | {repository} | {commit} | {licence} |\n".format(**source) for source in SOURCES.values())
    with open(path, "w", encoding="utf-8") as f:
        f.write(old + f"""
## Consoles and folders

`systems.tsv` and `folders/*.tsv` are built by `build/systems.py` from the files below. Only facts are taken: folder names, file types and emulator names. The names of consoles, the rules for shared folders and the list of folders left out are our own, in `build/`.

Miyoo publishes no list for its stock system, so `miyoo-stock` uses the consoles built into Onion, which replaced that system. ArkOS published its last lists in 2020, so `arkos` uses dArkOS for the same devices, by the same author.

`default_emulator` is what the launcher starts when nobody chose anything. Where it depends on the device, the most common one comes first and `emulator_note` says the rest. ES-DE's is the first command of its list. RetroArch has none: it asks for a core on the first start (`menu/cbs/menu_cbs_ok.c`, v1.22.2). RetroPie's come from its package scripts, read for six kinds of devices. Recalbox's is the core with the lowest priority in its `system.ini`; the board can change it. Miyoo's and Anbernic's stock systems publish no list, and GarlicOS keeps its own on the card, so theirs aren't known. Neither is Console Launcher's. NeoStation's is the core that it marks for RetroArch.

| Source | Repository | Commit | Licence |
| --- | --- | --- | --- |
{rows}""")

def main():
    databases = git("-C", fetch("libretro-database"), "ls-tree", "--name-only", "HEAD", "rdb/").splitlines()
    known = {os.path.basename(f)[:-4] for f in databases}
    for row in NAMES.values():
        for database in filter(None, row["libretro_db"].split("; ")):
            if database not in known: problems.append(f"systems.tsv: {row['id']}: no RetroArch database {database!r}")
    tables, aliases, supported = {}, collections.defaultdict(set), set()
    for target, entries in FOLDER_SETS.items():
        entries = entries()
        rows = tables[target] = folder_table(target, entries)
        print(f"{target:16} {len(entries):4} in the original list {len(rows):4} consoles")
        for console, row in rows.items():
            if row["folder"]: supported.add(console)
            if row["folder"] and not row["note"] and target not in WITHOUT_A_SIGN:
                for name in [row["folder"], *row["also"].split(",")]: aliases[tag(name)].add(console)
    problems.extend(f"systems.tsv: no target supports {i}" for i in NAMES if i not in supported)
    if problems: sys.exit("\n".join(problems))

    # RetroArch and plain folders have no names of their own, so they get the ids.
    tables["vault"] = {i: {**dict.fromkeys(COLUMNS, ""), "folder": i} for i in NAMES}
    tables["launchbox"] = launchbox()
    for target in ["vault", "launchbox"]:
        for console, row in tables[target].items(): complete_default(target, console, row)
    for target, rows in tables.items():
        write(f"folders/{target}.tsv", COLUMNS, [[{**row, "system": i}[c] for c in COLUMNS] for i, row in sorted(rows.items())])
    rows = []
    for console, row in sorted(NAMES.items()):
        met = (n for n, owners in aliases.items() if owners == {console} and n not in unclear and n not in AMBIGUOUS
               and n not in {name for _, name in NAMES_OF_ONE})
        mine = row["aliases"].split(",") + sorted(met)
        row["aliases"] = ",".join(dict.fromkeys(n for n in mine if n and n != console))
        rows.append([row[c] for c in ("id", "name", "mark", "libretro_db", "aliases")])
    write("systems.tsv", ["id", "name", "mark", "libretro_db", "aliases"], rows)
    write_sources()

main()
