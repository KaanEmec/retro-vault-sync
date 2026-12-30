#!/bin/bash
# Runs a test script (main-path.mjs by default) against a built app in a container with a
# virtual display. From code/: scripts/app-test/run.sh <AppImage or binary> <empty work folder> [script]
# Needs podman (or docker) and Node; the invented library is written with cargo.
set -euo pipefail
APP=$(realpath "$1"); WORK=$(realpath "$2"); HERE=$(dirname "$(realpath "$0")")
SCRIPT=${3:-main-path.mjs}
mkdir -p "$WORK"/{vault,card}
[ -d "$WORK/source" ] || cargo run -q -p fixtures --example layout -- a "$WORK/source"
chmod -R a-w "$WORK/source"
podman build -q -t rvs-app-test "$HERE" >/dev/null
DRIVER=$(command -v tauri-driver); NODE=$(dirname "$(dirname "$(command -v node)")")
podman run --rm --userns=keep-id -e HOME=/tmp/home -e DISPLAY=:99 -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -e PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin -e WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  -v "$DRIVER:/usr/local/bin/tauri-driver:ro" -v "$NODE:/opt/node:ro" -v "$HERE:$HERE:ro" \
  -v "$APP:$APP:ro" -v "$WORK:$WORK" rvs-app-test bash -c "
    mkdir -p /tmp/home; Xvfb :99 -screen 0 1400x900x24 >/dev/null 2>&1 & sleep 1
    eval \$(dbus-launch --sh-syntax); tauri-driver --port 4444 >/tmp/driver.log 2>&1 & sleep 1
    node '$HERE/$SCRIPT' '$APP' '$WORK'"
