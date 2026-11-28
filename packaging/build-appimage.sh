#!/usr/bin/env bash
# Builds Molina-x86_64.AppImage.
# Needs: curl, rust, cargo, gtk4-devel, libadwaita-devel (see README).
set -euo pipefail
cd "$(dirname "$0")/.."

# 1. Build the program.
cargo build --release

# 2. Download the AppImage tools (once).
mkdir -p build-appimage && cd build-appimage
for f in linuxdeploy-x86_64.AppImage linuxdeploy-plugin-gtk.sh; do
  [ -f "$f" ] || curl -fsSL -o "$f" \
    "https://github.com/linuxdeploy/$( [ "$f" = linuxdeploy-plugin-gtk.sh ] && echo linuxdeploy-plugin-gtk/raw/master/linuxdeploy-plugin-gtk.sh || echo linuxdeploy/releases/download/continuous/$f )"
  chmod +x "$f"
done

# 3. Collect everything into an AppDir and pack it.
export DEPLOY_GTK_VERSION=4
./linuxdeploy-x86_64.AppImage --appimage-extract-and-run \
  --appdir AppDir \
  --executable ../target/release/molina \
  --desktop-file ../data/io.github.brunonix.Molina.desktop \
  --icon-file ../data/io.github.brunonix.Molina.svg \
  --plugin gtk \
  --output appimage

echo "Done. Your AppImage is in build-appimage/"
