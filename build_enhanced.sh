#!/bin/bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
BUILD_ROOT="/tmp/micflow_dmg_build"
WORK_DIR="$BUILD_ROOT/workspace"
OUTPUT_DIR="$ROOT_DIR/release-dmg"

echo "Preparing temporary ASCII build path..."
rm -rf "$BUILD_ROOT"
mkdir -p "$BUILD_ROOT"
mkdir -p "$OUTPUT_DIR"

rsync -a \
  --exclude ".git" \
  --exclude "src-tauri/target" \
  --exclude "release-dmg" \
  "$ROOT_DIR/" "$WORK_DIR/"

echo "Building DMG in $WORK_DIR ..."
cd "$WORK_DIR"
npm run tauri build -- --bundles dmg

echo "Collecting artifacts..."
find "$WORK_DIR/src-tauri/target/release/bundle/dmg" -maxdepth 1 -name "*.dmg" -exec cp {} "$OUTPUT_DIR/" \;

echo "Done."
echo "DMG output:"
find "$OUTPUT_DIR" -maxdepth 1 -name "*.dmg" -print
