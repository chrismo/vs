#!/usr/bin/env bash5
# Build vs and link it into ~/.local/bin ($LOCAL_BIN). Safe to re-run. Nothing
# rebuilds vs after a pull: re-run this, or cargo build --release.
set -euo pipefail

REPO_DIR="$(cd "$(dirname "$0")" && pwd)"

# bin/vs links to target/release/vs, so the build goes there whatever the
# environment says.
unset CARGO_TARGET_DIR

cargo=${CARGO:-cargo}
command -v "$cargo" >/dev/null || { echo "! Cannot install vs: needs cargo to build it (https://rustup.rs)" >&2; exit 1; }
"$cargo" build --release --quiet --manifest-path "$REPO_DIR/Cargo.toml" \
  || { echo "! Cannot install vs: cargo build failed" >&2; exit 1; }
echo "✓ Built vs"

LOCAL_BIN="${LOCAL_BIN:-$HOME/.local/bin}"
mkdir -p "$LOCAL_BIN"
dest="$LOCAL_BIN/vs"
if [[ -e $dest && ! -L $dest ]]; then
  echo "! Cannot install vs: $dest exists and is not a symlink" >&2
  exit 1
fi
ln -sfn "$REPO_DIR/bin/vs" "$dest"
echo "✓ Linked vs -> $LOCAL_BIN/"

# Profiles by name: $XDG_CONFIG_HOME/vs/profiles/<name>.json. Links only, and
# never over a file someone wrote there.
profiles="${XDG_CONFIG_HOME:-$HOME/.config}/vs/profiles"
mkdir -p "$profiles"
for src in "$REPO_DIR"/profiles/*.json; do
  dest="$profiles/$(basename "$src")"
  if [[ -e $dest && ! -L $dest ]]; then
    echo "⚠ Left $dest alone: it is not a link"
  else
    ln -sfn "$src" "$dest"
    echo "✓ Linked profile $(basename "$src" .json)"
  fi
done
