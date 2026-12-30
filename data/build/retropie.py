"""Finds the emulator that RetroPie starts for each console, for systems.py.

RetroPie has no list of defaults. Each package has a script that adds its emulators, and the first one
added as a default stays it. The scripts ask what device they run on, so the answer differs. They are read
here with a few lines of shell understood, and nothing from them is executed.
"""
import collections, os, re

# What a script can ask about, as `scriptmodules/system.sh` sets it. The most common devices come first.
DEVICES = {
    "Raspberry Pi 4 or 5": "rpi4 rpi5 rpi 64bit aarch64 gles gles3 gles31 mesa kms",
    "Raspberry Pi 4 with a 32-bit system": "rpi4 rpi 32bit arm armv8 neon gles gles3 gles31 mesa kms",
    "Raspberry Pi 3": "rpi3 rpi 32bit arm armv8 neon gles videocore dispmanx",
    "Raspberry Pi 2": "rpi2 rpi 32bit arm armv7 neon gles videocore dispmanx",
    "Raspberry Pi 1 or Zero": "rpi1 rpi 32bit arm armv6 gles videocore dispmanx",
    "PC": "native 64bit x86 x86_64 gl vulkan x11",
}


def is_enabled(flags, device):
    """`!all rpi` means only on a Raspberry Pi. Conditions on the compiler are taken as met."""
    enabled = True
    for flag in flags.split():
        if flag == "!all": enabled = False
        elif flag in device: enabled = True
        elif flag[1:] in device and flag[0] == "!": enabled = False
    return enabled

def section_of(sections, device):
    """`opt arm=main` means optional, but part of the basic install on ARM."""
    section, *others = sections.split()
    for other in others:
        flag, _, name = other.partition("=")
        if flag in device: section = name
    return section

def holds(condition, device, values):
    """The tests used around the defaults: isPlatform and [[ ]] with ==, =~, && and ||. Others count as false."""
    if m := re.fullmatch(r'(! )?isPlatform "?(\w+)"?', condition): return (m[2] in device) != bool(m[1])
    if not (m := re.fullmatch(r"\[\[ (.*) \]\]", condition)): return False
    def one(test):
        t = re.fullmatch(r'(\S+) (==|=~|!=) "?(.*?)"?', test)
        if not t: return False
        left = fill(t[1].strip('"'), values)
        return bool(re.search(t[3], left)) if t[2] == "=~" else (left == t[3]) == (t[2] == "==")
    return any(all(one(t) for t in part.split(" && ")) for part in m[1].split(" || "))

def fill(text, values):
    return re.sub(r"\$\{?(\w+)\}?", lambda m: values.get(m[1], m[0]), text)

def steps(condition_line):
    """Splits `a && b && c`, but not inside [[ ]]."""
    return re.split(r" && (?![^\[]*\]\])", condition_line)

def run(lines, device, values, added):
    """Follows loops, conditions and simple assignments, and collects (console, emulator, whether it wants to be the default)."""
    at = 0
    while at < len(lines):
        line = lines[at]
        if m := re.match(r"for (\w+) in (.+?); do$", line):
            end = block_end(lines, at, r"for .*; do$|while .*; do$|until .*; do$", "done")
            words = re.sub(r'"\$\{(\w+)\[@\]\}"', lambda a: values.get(a[1], ""), m[2])
            for word in re.findall(r'"([^"]*)"|(\S+)', words):
                values[m[1]] = word[0] or word[1]
                run(lines[at + 1:end], device, values, added)
            at = end
        elif line.startswith("if ") and line.endswith("; then"):
            end = block_end(lines, at, r"if .*; then$", "fi")
            run(chosen_branch(lines[at:end], device, values), device, values, added)
            at = end
        else:
            *conditions, action = steps(line)
            if all(holds(c, device, values) for c in conditions): act(action, values, added)
        at += 1

def block_end(lines, start, opens, closes):
    depth = 0
    for at in range(start, len(lines)):
        if re.match(opens, lines[at]): depth += 1
        elif lines[at] == closes or lines[at].startswith(closes + " "): depth -= 1
        if depth == 0: return at
    raise ValueError(f"no {closes} for {lines[start]!r}")

def chosen_branch(lines, device, values):
    depth, branches = 0, []
    for line in lines:
        if re.match(r"if .*; then$", line): depth += 1
        if depth == 1 and re.match(r"(if|elif) .*; then$|else$", line): branches.append((line, []))
        else: branches[-1][1].append(line)
        if line == "fi": depth -= 1
    for head, body in branches:
        condition = re.sub(r"^(if|elif) |; then$", "", head)
        if head == "else" or all(holds(c, device, values) for c in steps(condition)): return body
    return []

def act(action, values, added):
    if m := re.match(r'(?:local )?(\w+)=\((.*)\)$', action): values[m[1]] = fill(m[2], values)
    elif m := re.match(r'(?:local )?(\w+)="?([^"]*)"?$', action): values[m[1]] = fill(m[2], values)
    elif m := re.match(r'addEmulator "?(\S+?)"? "(.+?)"\s+"(.+?)" ', action):
        is_default, name, console = (fill(part, values) for part in m.groups())
        added.append((console, name, is_default == "1"))

def script(path):
    with open(path, encoding="utf-8") as f: text = f.read()
    header = dict(re.findall(r'^rp_module_(\w+)="(.*)"$', text, re.M))
    text = re.sub(r"<<-? ?(\w+)\n.*?^\1$", "", text, flags=re.M | re.S)   # files the script writes
    text = re.sub(r"=\(\s*\n(.*?)\n\s*\)", lambda m: "=(" + " ".join(m[1].split()) + ")", text, flags=re.S)
    body = re.search(r"^function configure_\S+\(\) \{\n(.*?)^\}", text, re.M | re.S)
    lines = [line.strip() for line in (body[1] if body else "").splitlines()]
    return header, [line for line in lines if line and not line.startswith("#")]

def defaults(folder):
    """The default emulator of each console and what to know about it. Where devices differ, the most common
    one comes first: `lr-snes9x or lr-snes9x2010`."""
    kinds = ("emulators", "libretrocores", "ports")   # in the order of installation
    scripts = [script(os.path.join(folder, "scriptmodules", kind, name))
               for kind in kinds for name in sorted(os.listdir(os.path.join(folder, "scriptmodules", kind)))]
    basic, optional = collections.defaultdict(dict), collections.defaultdict(dict)   # console: emulator: devices
    asked = {}   # consoles with emulators of which none wants to be the default: whether the basic install has one
    for name, flags in DEVICES.items():
        device, taken = set(flags.split()), set()
        for header, lines in scripts:
            if not is_enabled(header.get("flags", ""), device): continue
            added = []
            run(lines, device, {"md_id": header["id"], "md_mode": "install"}, added)
            is_basic = section_of(header["section"], device) in ("core", "main")
            for console, emulator, is_default in added:
                asked[console] = asked.get(console) or is_basic
                if not is_default or is_basic and console in taken: continue   # the first one stays the default
                if is_basic: taken.add(console)
                (basic if is_basic else optional)[console].setdefault(emulator, []).append(name)
    return {console: describe(basic.get(console, {}), optional.get(console, {}), asked[console]) for console in asked}

def describe(basic, optional, asks_in_basic_install):
    if basic:
        choices = sorted(basic.items(), key=lambda choice: -len(choice[1]))
        none = [d for d in DEVICES if not any(d in devices for devices in basic.values())]
        if len(choices) == 1 and not none: return choices[0][0], ""
        parts = [f"{emulator} on {', '.join(devices)}" for emulator, devices in choices]
        if none: parts.append(f"none on {', '.join(none)}")
        return " or ".join(basic_name for basic_name, _ in choices), f"Differs by device: {'; '.join(parts)}."
    if asks_in_basic_install: return "", "None. RetroPie asks on the first start."
    if len(optional) == 1: return next(iter(optional)), "From an optional package."
    if optional: return "", f"None at first. The optional package installed first becomes it: {', '.join(optional)}."
    return "", "None. RetroPie asks on the first start, once an optional package is installed."
