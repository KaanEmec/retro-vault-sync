#!/bin/bash
# Runs a test script (main-path.mjs by default) against a built app in a container with a
# virtual display. From code/: scripts/app-test/run.sh <AppImage or binary> <empty work folder> [script]
# part.mjs and media.mjs take the other routes of the import wizard and write their own sources.
# The other scripts end in a problem: stop.mjs, full-drive.mjs, unplugged.mjs and share.mjs.
# Needs podman (or docker) and Node; the invented library is written with cargo.
# Folders in <work>/drives appear as drives in /mnt, which a script can unplug by renaming one.
# /mnt/SMALL is a 700 MB drive that a script can fill, and <work>/fstab is the system's list
# of shares.
set -euo pipefail
APP=$(realpath "$1"); WORK=$(realpath "$2"); HERE=$(dirname "$(realpath "$0")")
SCRIPT=${3:-main-path.mjs}
mkdir -p "$WORK"/{vault,card} "$WORK/drives/SMALL"
touch "$WORK/fstab"
if [ "$SCRIPT" = main-path.mjs ]; then
  [ -d "$WORK/source" ] || cargo run -q -p fixtures --example layout -- a "$WORK/source"
  chmod -R a-w "$WORK/source"
fi
podman build -q -t rvs-app-test "$HERE" >/dev/null
DRIVER=$(command -v tauri-driver); NODE=$(dirname "$(dirname "$(command -v node)")")
podman run --rm --userns=keep-id -e HOME=/tmp/home -e DISPLAY=:99 -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -e PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin -e WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  -v "$DRIVER:/usr/local/bin/tauri-driver:ro" -v "$NODE:/opt/node:ro" -v "$HERE:$HERE:ro" \
  -v "$APP:$APP:ro" -v "$WORK:$WORK" -v "$WORK/fstab:/etc/fstab" \
  -v "$WORK/drives:/mnt" --tmpfs /mnt/SMALL:rw,size=700m,mode=1777 rvs-app-test bash -c "
    mkdir -p /tmp/home; Xvfb :99 -screen 0 1400x900x24 >/dev/null 2>&1 & sleep 1
    eval \$(dbus-launch --sh-syntax); tauri-driver --port 4444 >/tmp/driver.log 2>&1 & sleep 1
    node '$HERE/$SCRIPT' '$APP' '$WORK'"
