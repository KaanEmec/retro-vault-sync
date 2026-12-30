#!/usr/bin/env python3
"""Writes data/build/crosswalk-differences.tsv: where folders/*.tsv differ from an earlier hand-made
list of the names that launchers use (one column per launcher), and why.

Usage, from the repository root: python3 -I data/build/crosswalk.py <crosswalk.tsv>

Run it after systems.py. It stops at a difference without a reason. Reasons that no rule here gives are
kept by hand in crosswalk-reasons.tsv.
"""
import csv, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.dirname(HERE)
# Column of the list and our table. Recalbox is in the list, but isn't a target.
TARGETS = {"es_de": "es-de-linux", "batocera": "batocera", "knulli": "knulli", "retrobat": "retrobat",
           "retropie": "retropie", "rocknix": "rocknix"}
HEADER = ["target", "list_system", "list_name", "system", "folder", "reason"]


def table(path):
    with open(path, encoding="utf-8") as f:
        return list(csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE))

def owners():
    systems = table(os.path.join(DATA, "systems.tsv"))
    owner = {row["id"]: row["id"] for row in systems}
    for row in systems:
        for alias in filter(None, row["aliases"].split(",")): owner.setdefault(alias.lower(), row["id"])
    return owner

def main(path):
    owner = owners()
    left_out = {n.strip().lower(): row["reason"] for row in table(os.path.join(HERE, "left-out.tsv")) for n in row["folders"].split(",")}
    by_hand = {(row["system"], t): row["reason"] for row in table(os.path.join(HERE, "crosswalk-reasons.tsv")) for t in row["target"].split()}
    folders = {t: {row["system"]: row for row in table(os.path.join(DATA, "folders", t + ".tsv")) if row["folder"]} for t in TARGETS.values()}
    differences, met, unexplained = [], {t: set() for t in folders}, []

    def add(target, name, cell, row, reason):
        ours = (row["system"], row["folder"]) if row else ("", "")
        if not reason: unexplained.append(f"{target}: {name} {cell} {ours}")
        differences.append([target, name, cell, *ours, reason])

    for line in table(path):
        for column, target in TARGETS.items():
            for cell in filter(None, (c.strip() for c in line[column].split(","))):
                name = line["canonical"]
                # `pico` means another console on other launchers, so the folder decides.
                row = folders[target].get(owner.get(name.lower())) or next((r for r in folders[target].values() if r["folder"] == cell and not r["note"]), None)
                if row: met[target].add(row["system"])
                if row and row["folder"] == cell: continue
                hand = by_hand.get((name, target))
                if hand: reason = hand
                elif not row: reason = left_out.get(name.lower()) or left_out.get(cell.lower())
                elif row["folder"].lower() == cell.lower(): reason = "The launcher writes its name for the console and the folder in different case."
                elif cell in row["also"].split(","): reason = "Another folder the launcher reads for this console. Games are written to one."
                elif target == "rocknix": reason = "The list has ROCKNIX's name for the console. Its games are in this folder."
                else: reason = ""
                add(target, name, cell, row, reason)
    for target, rows in folders.items():
        for system in sorted(rows.keys() - met[target]):
            add(target, "", "", rows[system], rows[system]["note"])
    if unexplained: sys.exit("no reason:\n" + "\n".join(unexplained))
    with open(os.path.join(HERE, "crosswalk-differences.tsv"), "w", encoding="utf-8", newline="") as f:
        for row in [HEADER, *sorted(differences)]: f.write("\t".join(row) + "\n")
    print(len(differences), "differences, each with a reason")


main(sys.argv[1])
