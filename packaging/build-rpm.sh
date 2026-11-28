#!/usr/bin/env bash
# Builds the Molina .rpm on Fedora.
# Needs: sudo dnf install rpm-build rust cargo gtk4-devel libadwaita-devel
set -euo pipefail
cd "$(dirname "$0")/.."

NAME=molina
VERSION=0.1.0

# 1. Make the source tarball from git (only committed files).
mkdir -p ~/rpmbuild/SOURCES ~/rpmbuild/SPECS
git archive --format=tar.gz --prefix="$NAME-$VERSION/" -o ~/rpmbuild/SOURCES/$NAME-$VERSION.tar.gz HEAD

# 2. Build.
cp packaging/molina.spec ~/rpmbuild/SPECS/
rpmbuild -ba ~/rpmbuild/SPECS/molina.spec

echo "Done. Your package is in ~/rpmbuild/RPMS/"
