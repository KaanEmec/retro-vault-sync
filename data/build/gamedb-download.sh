#!/bin/sh
# Downloads the lists the game database is built from. Usage: gamedb-download.sh <folder>
# No-Intro blocks automated downloads: fetch its daily pack by hand in a browser
# (datomatic.no-intro.org) and put the zip or the .dat files into <folder>/no-intro/.
# Redump's robots.txt blocks /datfile/ since December 2026: fetch the lists named under
# `redump` in ../gamedb/lists.tsv by hand from redump.info and put them into <folder>/redump/.
set -eu

out=${1:?usage: gamedb-download.sh <folder>}
table=$(dirname "$0")/../gamedb/lists.tsv
mame_tag=${MAME_TAG:-mame0289}
tab=$(printf '\t')
get() { curl --fail --silent --show-error --location --retry 2 --max-time 300 -o "$2" "$1"; }

mkdir -p "$out/redump" "$out/mame" "$out/retool" "$out/no-intro"
printf '%s\n' "$mame_tag" >"$out/mame/version.txt"

while IFS="$tab" read -r source list system download; do
  case $source in
    mame) get "https://raw.githubusercontent.com/mamedev/mame/$mame_tag/hash/$download.xml" "$out/mame/$download.xml" ;;
  esac || echo "not downloaded: $source $list" >&2
done <"$table"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
get https://github.com/unexpectedpanda/retool-clonelists-metadata/archive/refs/heads/main.zip "$tmp/retool.zip"
unzip -q -j -o "$tmp/retool.zip" '*/clonelists/*.json' -d "$out/retool"
