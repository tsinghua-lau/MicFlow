#!/bin/bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
SRC_TAURI_DIR="$ROOT_DIR/src-tauri"
STAMP_FILE="$SRC_TAURI_DIR/target/.project-root"
CURRENT_ROOT="$ROOT_DIR"

mkdir -p "$(dirname "$STAMP_FILE")"

if [[ -f "$STAMP_FILE" ]]; then
  PREVIOUS_ROOT="$(cat "$STAMP_FILE")"
  if [[ "$PREVIOUS_ROOT" != "$CURRENT_ROOT" ]]; then
    echo "Detected project path change:"
    echo "  old: $PREVIOUS_ROOT"
    echo "  new: $CURRENT_ROOT"
    echo "Cleaning stale Rust/Tauri build cache..."
    (cd "$SRC_TAURI_DIR" && cargo clean)
  fi
fi

printf '%s' "$CURRENT_ROOT" > "$STAMP_FILE"

exec npx tauri "$@"
