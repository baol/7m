#!/usr/bin/env bash
# Put the pack of scene bricks listed in packaging/bricks.txt into assets/world/v11/.
#
#   scripts/fetch-bricks.sh
#
# A folder unpacked from that pack is kept. A folder there of another origin (your own bake)
# is never overwritten: the script stops and says so. While no pack is listed, the folder
# has to be there already.
# Needs: curl, unzip, and sha256sum or shasum.
set -euo pipefail

cd "$(dirname "$0")/.."
LIST=packaging/bricks.txt
DIR=assets/world/v11
FROM=assets/world/pack.txt
BASE=$(sed -n 's/^base *= *//p' "$LIST" | head -n1)
read -r want name < <(grep -E '^[0-9a-f]{64}  ' "$LIST" || true) || true

if [ -z "${want:-}" ]; then
  [ -f "$DIR/index.m7i" ] || { echo "$LIST lists no pack yet, and $DIR holds no scene bricks" >&2; exit 1; }
  echo "$LIST lists no pack yet: $DIR is taken as it is"
  exit 0
fi
[ -n "$BASE" ] || { echo "$LIST has no 'base = URL' line" >&2; exit 1; }
if [ -e "$DIR" ]; then
  if [ "$(cat "$FROM" 2>/dev/null)" = "$want" ]; then
    echo "ok       $name"
    exit 0
  fi
  echo "$DIR is not the pack in $LIST (your own bake, or an earlier pack?)." >&2
  echo "Move it away to fetch that pack." >&2
  exit 1
fi

sum() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -c1-64
}

mkdir -p assets/world
part="assets/world/$name.part"
echo "fetching $name"
curl -fsSL --retry 3 -o "$part" "$BASE/$name"
if [ "$(sum "$part")" != "$want" ]; then
  rm -f "$part"
  echo "$name: SHA-256 does not match $LIST" >&2
  exit 1
fi
rm -rf "$DIR.part"
unzip -q "$part" -d "$DIR.part"
[ -f "$DIR.part/index.m7i" ] || { echo "$name holds no index.m7i" >&2; exit 1; }
mv "$DIR.part" "$DIR"
echo "$want" > "$FROM"
rm -f "$part"
