#!/usr/bin/env bash
# release-files.sh <tag> <bundles folder> <out folder>
#
# Gathers what .github/workflows/release.yml built: the disk image, the Windows installer, the
# AppImage and the deb. Adds the source of the tag and writes SHA256SUMS for all of them.
# GitHub turns spaces in the names of release files into dots, so the names lose their spaces
# here, before the checksums are written.
set -euo pipefail

tag=$1 bundles=$2 out=$3
version=${tag#v}
mkdir -p "$out"

for kind in dmg exe AppImage deb; do
  found=0
  while IFS= read -r -d '' file; do
    name=$(basename "$file")
    name=${name// /-}
    if [ -e "$out/$name" ]; then
      echo "two files are named $name" >&2
      exit 1
    fi
    cp "$file" "$out/$name"
    found=$((found + 1))
  done < <(find "$bundles" -type f -name "*.$kind" -print0)
  if [ "$found" -eq 0 ]; then
    echo "no .$kind in $bundles" >&2
    exit 1
  fi
done

git archive --format=tar.gz --prefix="retro-vault-sync-$version/" \
  -o "$out/retro-vault-sync-$version-source.tar.gz" "$tag"

cd "$out"
rm -f SHA256SUMS
files=(*)
sha256sum -- "${files[@]}" > SHA256SUMS
cat SHA256SUMS
