#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
NAME="hedaya"
TOPDIR="$ROOT/rpmbuild"
DIST_DIR="$ROOT"

rm -rf "$TOPDIR"
mkdir -p "$TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

if [[ ! -d "$ROOT/vendor" ]]; then
  echo "vendor/ is missing. Run: cargo vendor vendor" >&2
  exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/${NAME}-${VERSION}"
tar -C "$ROOT" \
  --exclude=./rpmbuild \
  --exclude=./target \
  --exclude=./.git \
  --exclude=./*.rpm \
  -cf - . | tar -C "$STAGE/${NAME}-${VERSION}" -xf -
tar -C "$STAGE" -czf "$TOPDIR/SOURCES/${NAME}-${VERSION}.tar.gz" "${NAME}-${VERSION}"
cp "$ROOT/packaging/hedaya.spec" "$TOPDIR/SPECS/"

rpmbuild --define "_topdir $TOPDIR" -ba "$TOPDIR/SPECS/hedaya.spec"

find "$TOPDIR/RPMS" -name '*.rpm' -exec cp -v {} "$DIST_DIR/" \;
echo "Built RPM packages in $DIST_DIR"
