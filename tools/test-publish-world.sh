#!/usr/bin/env bash
# Test scripts/publish-world.sh against a local S3 stand-in (tools/s3-stand-in.py): no
# network, no credentials, nothing outside a temporary folder.
#
#   tools/test-publish-world.sh
#
# Checked: the order (each level whole before its parents, the licence, the directories,
# then their lists last), the folder of the map format (v10/), Cache-Control by key, the
# fixed names read back through the endpoint (the rest through the public address), a
# fixed name held with another Cache-Control uploaded again, paging
# of the bucket's listing, nothing uploaded twice, a changed directory uploaded again,
# pictures from above and their lists, a damaged read-back stopping the run before the
# directories, a held object of another size stopping it, --dry-run writing nothing, a
# wrong key refused, the keys read from a keys file when they are not in the environment
# (and never printed); two areas published in turn into one folder, their shared directory
# merged (each area's part kept when the other is published again, an area's part leaving a
# directory it no longer reaches); scene bricks (v11/). Needs bash, curl with --aws-sigv4, python3, and the 7m
# binary for the merge (M7_BIN, default target/release/7m).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD
tmp=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && { kill "$pid"; wait "$pid" || true; } 2>/dev/null; rm -rf "$tmp"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
pass() { echo "ok   $*"; }

VF=v$(sed -n 's/^pub const WORLD_VERSION: u32 = \([0-9]*\);/\1/p' crates/m7-scene/src/world.rs)
[ "$VF" != v ] || fail "no world version found"
# A level-5 object of areas (m7_scene::world::AreaParts): FILE then AREA:BYTES... (the parts'
# bytes do not matter here; each part's are its area's name repeated to that length).
areas() {
  python3 -I - "$@" <<'PY'
import struct, sys
out, parts = sys.argv[1], sorted(a.split(":") for a in sys.argv[2:])
b = b"M7AREAS\0" + struct.pack("<II", 1, len(parts))
for name, n in parts:
    body = (name.encode() * int(n))[:int(n)]
    b += struct.pack("<H", len(name)) + name.encode() + struct.pack("<Q", len(body)) + body
h = 0xcbf29ce484222325
for c in b:
    h = ((h ^ c) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
open(out, "wb").write(b + struct.pack("<Q", h))
PY
}
# The areas of a level-5 object in the bucket, as "area:length ..." (sorted).
held_areas() {
  python3 -I - "$store/objects/$1" <<'PY'
import struct, sys
b = open(sys.argv[1], "rb").read()
n, at, out = struct.unpack("<I", b[12:16])[0], 16, []
for _ in range(n):
    k = struct.unpack("<H", b[at:at + 2])[0]; name = b[at + 2:at + 2 + k].decode(); at += 2 + k
    m = struct.unpack("<Q", b[at:at + 8])[0]; at += 8 + m
    out.append("%s:%d" % (name, m))
print(" ".join(sorted(out)) if b[:8] == b"M7INDEX\0" else " ".join(out))
PY
}
# The directories the bucket's index names (tokens, sorted).
indexed() {
  python3 -I - "$store/objects/$VF/index.m7i" <<'PY'
import struct, sys
b = open(sys.argv[1], "rb").read()
assert b[:8] == b"M7INDEX\0", "not an index"
n, at, out = struct.unpack("<I", b[12:16])[0], 16, []
for _ in range(n):
    k = b[at]; out.append(b[at + 1:at + 1 + k].decode()); at += 1 + k
print(" ".join(sorted(out)) if b[:8] == b"M7INDEX\0" else " ".join(out))
PY
}

# A small world (names as the bake writes them; the bytes of the objects below the
# directories do not matter here), in a folder whose path has a space.
world="$tmp/a world"
obj() { mkdir -p "$world/$VF/$1"; head -c "$3" /dev/urandom > "$world/$VF/$1/$2"; }
for k in 0 1 2 3 4 5 6; do obj 15 "4782140${k}c.$(printf '%016x' $((k + 1))).low.m7m" $((100 + k)); done
obj 15 47821404c.0000000000000101.full.m7m 300
obj 13 4782141.0000000000000201.m7t 200
obj 13 4782143.0000000000000202.m7t 210
obj 11 478214.0000000000000301.mid.m7m 150
obj 9 47821.0000000000000401.far.m7m 120
mkdir -p "$world/$VF/5"
areas "$world/$VF/5/4784.m7t" busa:80

store="$tmp/bucket"
mkdir -p "$store"
port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
python3 -I "$ROOT/tools/s3-stand-in.py" "$port" "$store" world-test AKTEST SKTEST/secret auto &
pid=$!
for _ in $(seq 50); do curl -s -o /dev/null "http://127.0.0.1:$port/public/x" && break; sleep 0.1; done

export M7_WORLD_BUCKET=world-test M7_WORLD_REGION=auto
export M7_WORLD_ENDPOINT="http://127.0.0.1:$port" M7_WORLD_PUBLIC="http://127.0.0.1:$port/public"
export R2_ACCESS_KEY_ID=AKTEST R2_SECRET_ACCESS_KEY=SKTEST/secret
# (no keys file of the machine's is ever read here)
export M7_WORLD_KEYS="$tmp/no-keys-here"
publish() { scripts/publish-world.sh --no-check "$@" "$world" > "$tmp/out" 2>&1; }
puts() { [ -f "$store/put.log" ] && wc -l < "$store/put.log" | tr -d ' ' || echo 0; }

# 1. A first publication.
publish || { cat "$tmp/out"; fail "the first publication"; }
[ "$(puts)" = 15 ] || fail "15 uploads expected, $(puts) done"
order=$(sed -e "s|^$VF/LICENCE.txt\$|L|" -e "s|^$VF/index.m7i\$|I|" -e "s|^$VF/\\([0-9]*\\)/.*|\\1|" "$store/put.log" | uniq | tr '\n' ' ')
[ "$order" = "15 13 11 9 L 5 I " ] || fail "order: $order"
grep -qv "^$VF/" "$store/put.log" && fail "a key outside $VF/: $(grep -v "^$VF/" "$store/put.log")"
[ "$(indexed)" = "4784" ] || fail "index: $(indexed)"
pass "first publication: 15 objects under $VF/, levels 15 13 11 9, then the licence, the directory and the index"
cc() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["cache_control"])' "$store/objects/$1.meta"; }
[ "$(cc $VF/5/4784.m7t)" = "public, max-age=300" ] || fail "directory Cache-Control: $(cc $VF/5/4784.m7t)"
[ "$(cc $VF/LICENCE.txt)" = "public, max-age=300" ] || fail "licence Cache-Control"
[ "$(cc $VF/index.m7i)" = "public, max-age=300" ] || fail "index Cache-Control"
[ "$(cc $VF/13/4782141.0000000000000201.m7t)" = "public, max-age=31536000, immutable" ] || fail "tile Cache-Control"
cmp -s "$store/objects/$VF/LICENCE.txt" packaging/world/LICENCE.txt || fail "licence bytes"
classes=$(cat "$store"/objects/$VF/*/*.meta "$store/objects/$VF/LICENCE.txt.meta" | python3 -I -c 'import json, sys; print(sorted({json.loads(l)["class"] for l in sys.stdin.read().replace("}{", "}\n{").splitlines()}))')
[ "$classes" = "[None]" ] || fail "storage classes: $classes"
pass "Cache-Control by key; no storage class asked for; the licence's bytes"
# (the fixed names read back through the endpoint, the objects named by their checksums
# through the public address)
grep -qE "^$VF/(5/|index.m7i|LICENCE.txt)" "$store/public.log" && fail "a fixed name read back through the public address: $(grep -E "^$VF/(5/|index.m7i|LICENCE.txt)" "$store/public.log" | tr '\n' ' ')"
[ "$(grep -cE "^$VF/(5/|index.m7i$|LICENCE.txt$)" "$store/get.log")" = 3 ] || fail "fixed names read back through the endpoint: $(tr '\n' ' ' < "$store/get.log")"
[ "$(grep -cE "^$VF/(9|11|13|15)/" "$store/public.log")" = 12 ] || fail "objects read back through the public address: $(tr '\n' ' ' < "$store/public.log")"
pass "the licence, the directory and the index read back through the endpoint; the objects through the public address"

# 2. Again: nothing to do (the listing comes in pages of five).
publish || { cat "$tmp/out"; fail "the second publication"; }
[ "$(puts)" = 15 ] || fail "uploaded again: $(tail -n +16 "$store/put.log" | tr '\n' ' ')"
grep -q "holds 15 objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
pass "published again: nothing uploaded, the 15 held objects listed over 3 pages"

# 3. A new chunk and a changed directory: those two, the chunk first.
obj 15 47821407c.0000000000000008.low.m7m 107
areas "$world/$VF/5/4784.m7t" busa:90
publish || { cat "$tmp/out"; fail "the third publication"; }
[ "$(tail -n +16 "$store/put.log" | tr '\n' ' ')" = "$VF/15/47821407c.0000000000000008.low.m7m $VF/5/4784.m7t " ] ||
  fail "third: $(tail -n +16 "$store/put.log" | tr '\n' ' ')"
pass "a new chunk and a changed directory: uploaded, the chunk first"

# 4. A read-back that differs: the run stops before the directories.
obj 15 47821408c.0000000000000009.low.m7m 109
areas "$world/$VF/5/4784.m7t" busa:95
echo $VF/15/47821408c.0000000000000009.low.m7m > "$store/damage"
n=$(puts)
if publish; then fail "a damaged read-back passed"; fi
grep -q "bytes differ" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damage"; }
grep -q "^$VF/5/" <(tail -n +$((n + 1)) "$store/put.log") && fail "a directory went up after a failed level"
rm "$store/damage"
pass "a damaged read-back stops the run; the directory not touched"

# 5. A held object of another size: stop, upload nothing.
n=$(puts)
head -c 999 /dev/urandom > "$world/$VF/13/4782141.0000000000000201.m7t"
if publish; then fail "another size passed"; fi
grep -q "another size" "$tmp/out" || { cat "$tmp/out"; fail "no word of the size"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a size mismatch"
head -c 200 /dev/urandom > "$world/$VF/13/4782141.0000000000000201.m7t"
pass "a held object of another size stops the run before any upload"

# 6. --dry-run: says what, writes nothing.
n=$(puts)
scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "dry run"; }
[ "$(puts)" = "$n" ] || fail "the dry run wrote"
grep -q "^$VF/5/4784.m7t$" "$tmp/out" || fail "the dry run does not list the changed directory"
pass "--dry-run lists what would go up and writes nothing"

# 7. A wrong key: refused at the listing.
if R2_SECRET_ACCESS_KEY=wrong scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "a wrong key passed"; fi
grep -q "cannot list" "$tmp/out" || { cat "$tmp/out"; fail "no word of the refusal"; }
grep -q "wrong" "$tmp/out" && fail "the secret was printed"
pass "a wrong key is refused, and not printed"

# 8. A large bucket (1,000 keys a page, 2,500 held): listed quickly.
python3 -I -c '
import hashlib, json, os, sys
store = sys.argv[1]
for k in range(2500):
    d = os.path.join(store, "objects", sys.argv[2], "15")
    p = os.path.join(d, "4782%05dc.%016x.low.m7m" % (k, 0x1000 + k))
    open(p, "wb").write(b"x")
    json.dump({"cache_control": "", "etag": hashlib.md5(b"x").hexdigest(), "class": None}, open(p + ".meta", "w"))
' "$store" "$VF"
echo 1000 > "$store/page"
t0=$(date +%s)
timeout 120 scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "listing a large bucket"; }
t=$(( $(date +%s) - t0 ))
grep -q "holds 25[0-9][0-9] objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
[ "$t" -le 30 ] || fail "listing 2,500 keys in pages of 1,000 took $t s"
pass "a bucket of 2,500 keys in pages of 1,000 listed in $t s"

# 9. Pictures from above and a directory's list of them (m7_scene::topview): a picture goes
# up with the objects of its level, for good; the list with the directories, last, and again
# when it changes.
rm -f "$store/page"
publish || { cat "$tmp/out"; fail "the publication before the pictures"; }
n=$(puts)
obj 13 4782141.00000000000000a1.top.m7p 400
obj 9 47821.00000000000000a2.top.m7p 300
areas "$world/$VF/5/4784.top.m7l" busa:60
publish || { cat "$tmp/out"; fail "the pictures' publication"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/13/4782141.00000000000000a1.top.m7p $VF/9/47821.00000000000000a2.top.m7p $VF/5/4784.top.m7l " ] ||
  fail "pictures: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc $VF/13/4782141.00000000000000a1.top.m7p)" = "public, max-age=31536000, immutable" ] || fail "picture Cache-Control"
[ "$(cc $VF/5/4784.top.m7l)" = "public, max-age=300" ] || fail "list Cache-Control: $(cc $VF/5/4784.top.m7l)"
n=$(puts)
areas "$world/$VF/5/4784.top.m7l" busa:70
publish || { cat "$tmp/out"; fail "the changed list"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/5/4784.top.m7l " ] || fail "changed list: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
pass "pictures go up with their levels, for good; a directory's list of them last, and again when it changes"

# 10. The keys from a keys file (NAME=value lines, `export` and quotes allowed, a comment
# and a command that must not run), with none in the environment; a missing file or a file
# without them refused, the secret never printed.
keyfile="$tmp/r2 keys.env"
printf '# the upload keys\nexport R2_ACCESS_KEY_ID="AKTEST"\nR2_SECRET_ACCESS_KEY=SKTEST/secret\r\nOTHER=$(touch %s)\n' "'$tmp/ran'" > "$keyfile"
chmod 600 "$keyfile"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$keyfile" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys from a file"; }
grep -q "holds" "$tmp/out" || { cat "$tmp/out"; fail "keys from a file: no listing"; }
grep -q "warning" "$tmp/out" && fail "a file of mode 600 warned about"
[ -e "$tmp/ran" ] && fail "the keys file was run"
grep -q "SKTEST" "$tmp/out" && fail "the secret was printed"
chmod 644 "$keyfile"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$keyfile" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys from a readable file"; }
grep -q "can be read by others" "$tmp/out" || fail "no warning for a file others can read"
if env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/none.env" scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "no keys passed"; fi
grep -q "no keys file" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing keys file"; }
printf 'S3_ACCESS_KEY_ID=AKTEST\nS3_SECRET_ACCESS_KEY="SKTEST/secret"\n' > "$tmp/s3 keys.env"
chmod 600 "$tmp/s3 keys.env"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/s3 keys.env" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys under the S3_ names in a file"; }
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY S3_ACCESS_KEY_ID=AKTEST S3_SECRET_ACCESS_KEY=SKTEST/secret M7_WORLD_KEYS="$tmp/none.env" \
  scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "keys under the S3_ names in the environment"; }
grep -q "SKTEST" "$tmp/out" && fail "the secret was printed"
echo "R2_ACCESS_KEY_ID=AKTEST" > "$tmp/half.env"
if env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/half.env" scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "half the keys passed"; fi
grep -q "holds no" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing secret"; }
pass "the keys from a keys file or under the S3_ names (not run, not printed; a warning when others can read it); none, or half, refused"

# 11. A second area into the same folder (v10/): it shares the directory 4784 with the first
# and has one of its own (477c). The bucket's directories are fetched through the endpoint
# and merged: the shared one holds both areas' parts; the directories go up after the
# objects, before their lists.
publish || { cat "$tmp/out"; fail "the first area, up to date"; }
etna="$tmp/etna world"
eobj() { mkdir -p "$etna/$VF/$1"; head -c "$3" /dev/urandom > "$etna/$VF/$1/$2"; }
eobj 15 47740001c.00000000000000e1.low.m7m 101
eobj 13 4774001.00000000000000e2.m7t 102
eobj 11 477400.00000000000000e3.mid.m7m 103
eobj 9 47741.00000000000000e4.far.m7m 104
mkdir -p "$etna/$VF/5"
areas "$etna/$VF/5/4784.m7t" etna:30
areas "$etna/$VF/5/477c.m7t" etna:31
areas "$etna/$VF/5/4784.top.m7l" etna:32
publish2() { scripts/publish-world.sh --no-check "$@" "$etna" > "$tmp/out" 2>&1; }
n=$(puts)
rm -f "$store/get.log"
publish2 || { cat "$tmp/out"; fail "the second area"; }
new=$(tail -n +$((n + 1)) "$store/put.log")
order=$(echo "$new" | sed -e "s|^$VF/index.m7i\$|I|" -e "s|^$VF/\([0-9]*\)/.*|\1|" | uniq | tr '\n' ' ')
[ "$order" = "15 13 11 9 5 I " ] || fail "second area's order: $order"
[ "$(indexed)" = "477c 4784" ] || fail "index after the second area: $(indexed)"
[ "$(echo "$new" | grep "^$VF/5/" | tr '\n' ' ')" = "$VF/5/477c.m7t $VF/5/4784.m7t $VF/5/4784.top.m7l " ] ||
  fail "second area's directories: $(echo "$new" | grep "^$VF/5/" | tr '\n' ' ')"
[ "$(held_areas "$VF/5/4784.m7t")" = "busa:95 etna:30" ] || fail "shared directory: $(held_areas "$VF/5/4784.m7t")"
[ "$(held_areas "$VF/5/477c.m7t")" = "etna:31" ] || fail "second area's own directory: $(held_areas "$VF/5/477c.m7t")"
[ "$(held_areas "$VF/5/4784.top.m7l")" = "busa:70 etna:32" ] || fail "shared list: $(held_areas "$VF/5/4784.top.m7l")"
# (the bucket's directories fetched first; then the fixed names' Cache-Control asked, and
# those uploaded read back)
[ "$(head -n 2 "$store/get.log" | sort | tr '\n' ' ')" = "$VF/5/4784.m7t $VF/5/4784.top.m7l " ] || fail "fetched: $(tr '\n' ' ' < "$store/get.log")"
pass "a second area: its objects, then the merged directories (both areas' parts), the merged list, the index of both"

# 12. The first area again, its directory changed: its part replaced, the second's kept.
areas "$world/$VF/5/4784.m7t" busa:96
n=$(puts)
publish || { cat "$tmp/out"; fail "the first area again"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/5/4784.m7t " ] || fail "first again: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(held_areas "$VF/5/4784.m7t")" = "busa:96 etna:30" ] || fail "after the first again: $(held_areas "$VF/5/4784.m7t")"
pass "an area published again replaces its own part only"

# 13. The second area again, no longer reaching 477c: the dry run says so and writes
# nothing; then its part leaves that directory, the shared one is untouched.
rm "$etna/$VF/5/477c.m7t"
n=$(puts)
publish2 --dry-run || { cat "$tmp/out"; fail "the second area's dry run"; }
[ "$(puts)" = "$n" ] || fail "the dry run wrote"
grep -q "^$VF/5/477c.m7t$" "$tmp/out" || { cat "$tmp/out"; fail "the dry run does not list the directory left"; }
publish2 || { cat "$tmp/out"; fail "the second area again"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/5/477c.m7t $VF/index.m7i " ] || fail "second again: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(indexed)" = "4784" ] || fail "index without the directory left: $(indexed)"
[ "$(held_areas "$VF/5/477c.m7t")" = "" ] || fail "the directory left: $(held_areas "$VF/5/477c.m7t")"
[ "$(held_areas "$VF/5/4784.m7t")" = "busa:96 etna:30" ] || fail "the shared one: $(held_areas "$VF/5/4784.m7t")"
pass "an area no longer reaching a directory leaves it, and the index; the dry run writes nothing"

# 13b. A fixed name held with the bytes but another Cache-Control (an index uploaded once
# with the year's): uploaded again, nothing else.
python3 -I -c '
import json, sys
p = sys.argv[1] + ".meta"
m = json.load(open(p)); m["cache_control"] = "public, max-age=31536000, immutable"; json.dump(m, open(p, "w"))
' "$store/objects/$VF/index.m7i"
n=$(puts)
rm -f "$store/head.log" "$store/get.log"
publish2 || { cat "$tmp/out"; fail "the index's Cache-Control"; }
grep -q "^$VF/index.m7i$" "$store/head.log" || fail "the index's Cache-Control not asked with HEAD"
# (and downloaded once: its read-back after the upload)
[ "$(grep -c "^$VF/index.m7i$" "$store/get.log")" = 1 ] || fail "the index downloaded to read its Cache-Control: $(tr '\n' ' ' < "$store/get.log")"
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/index.m7i " ] || fail "Cache-Control mended: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc $VF/index.m7i)" = "public, max-age=300" ] || fail "index Cache-Control after: $(cc $VF/index.m7i)"
pass "a fixed name held with another Cache-Control goes up again, alone"

# 14. A damaged directory in the bucket: the merge stops the run before any upload.
printf 'not a directory' > "$store/objects/$VF/5/477c.m7t"
n=$(puts)
if publish2; then fail "a damaged directory in the bucket passed"; fi
grep -q "could not be merged" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damaged directory"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a damaged directory"
pass "a damaged directory in the bucket stops the run before any upload"

# 15. Scene bricks (v11): what the lists name, the licences, the places, the lists and the
# index, in that order; an object no list names stays behind; the dry run through the public
# address needs no keys; a set without a brick the bucket holds is refused.
set11="$tmp/a set"
bricks() { # FOLDER CELL:KIND:SUM... of the level-5 cell 4784
  python3 -I - "$@" <<'PY'
import os, struct, sys
root, rows = sys.argv[1], []
for a in sys.argv[2:]:
    t, kind, s = a.split(":")
    code = ["brick", "heights", "coarse", "coarseheights"].index(kind) + 1
    level = 9 if len(t) == 5 else 11
    d = os.path.join(root, "open" if "heights" in kind else "osm", str(level))
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, "%s.%016x.%s.m7z" % (t, int(s), kind)), "wb").write((a * 40).encode())
    rows.append((int(t.ljust(16, "0"), 16), code, int(s)))
os.makedirs(os.path.join(root, "osm", "5"), exist_ok=True)
open(os.path.join(root, "osm/5/4784.list"), "wb").write(b"M7BLIST\0" + struct.pack("<II", 1, len(rows)) + b"".join(struct.pack("<QBQ", *r) for r in sorted(rows)))
open(os.path.join(root, "osm/5/4784.places"), "w").write("[]")
open(os.path.join(root, "index.m7i"), "wb").write(b"M7BINDX\0" + struct.pack("<IIQ", 1, 1, int("4784".ljust(16, "0"), 16)))
# (two pictures from above and their list, version 2)
body, tops = b"", [(13, "4782114c", 0x31), (11, "4782114", 0x32)]
for level, t, s in tops:
    os.makedirs(os.path.join(root, "osm", str(level)), exist_ok=True)
    open(os.path.join(root, "osm", str(level), "%s.%016x.top.m7p" % (t, s)), "wb").write(b"picture %d" % s)
    body += struct.pack("<BIIQ", level, 0, 0, s)
open(os.path.join(root, "osm/5/4784.top.m7l"), "wb").write(b"M7TOPS\0\0" + struct.pack("<IBBIII", 2, 2, 5, 0, 0, len(tops)) + body + struct.pack("<BIQ", 75, 512, 7) + b"\0" * 8)
for s in ("osm", "open"):
    open(os.path.join(root, s, "LICENCE.txt"), "w").write(s + " licence")
PY
}
bricks "$set11/v11" 4782114:brick:17 4782114:heights:18 478210c:brick:19 478210c:heights:18 47821:coarse:20 47821:coarseheights:21
echo stray > "$set11/v11/osm/11/4782114.00000000000000ff.brick.m7z"
echo stray > "$set11/v11/osm/13/4782114c.00000000000000fe.top.m7p"
publish11() { scripts/publish-world.sh --no-check "$@" "$set11" > "$tmp/out" 2>&1; }
n=$(puts)
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY scripts/publish-world.sh --no-check --dry-run --public "$set11" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the bricks' dry run"; }
[ "$(puts)" = "$n" ] || fail "the bricks' dry run wrote"
grep -q "holds 0 of the folder's 14 files" "$tmp/out" || { cat "$tmp/out"; fail "the bricks' dry run: what is held"; }
[ "$(grep -c '^v11/' "$tmp/out")" = 14 ] || { cat "$tmp/out"; fail "the bricks' dry run: what would go up"; }
if scripts/publish-world.sh --no-check --public "$set11" > "$tmp/out" 2>&1; then fail "--public without --dry-run passed"; fi
publish11 || { cat "$tmp/out"; fail "the bricks' publication"; }
new=$(tail -n +$((n + 1)) "$store/put.log")
[ "$(echo "$new" | sed -E 's#^v11/(osm|open)/(13|11|9)/.*#\2#' | uniq | tr '\n' ' ')" = "13 11 9 v11/osm/LICENCE.txt v11/open/LICENCE.txt v11/osm/5/4784.places v11/osm/5/4784.top.m7l v11/osm/5/4784.list v11/index.m7i " ] || fail "the bricks' order: $new"
echo "$new" | grep -qE "00000000000000f[ef]" && fail "an object no list names went up"
for k in osm/5/4784.list osm/5/4784.places osm/5/4784.top.m7l osm/LICENCE.txt open/LICENCE.txt index.m7i; do
  [ "$(cc v11/$k)" = "public, max-age=300" ] || fail "$k Cache-Control: $(cc v11/$k)"
done
[ "$(cc v11/open/11/478210c.0000000000000012.heights.m7z)" = "public, max-age=31536000, immutable" ] || fail "heights Cache-Control"
n=$(puts)
publish11 || { cat "$tmp/out"; fail "the bricks again"; }
[ "$(puts)" = "$n" ] || fail "bricks uploaded again"
M7_BIN=$(type -P true) scripts/publish-world.sh --dry-run --public "$set11" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the dry run of what is online"; }
grep -q "holds 14 of the folder's 14 files" "$tmp/out" && ! grep -q '^v11/' "$tmp/out" || { cat "$tmp/out"; fail "the dry run of what is online"; }
set11="$tmp/half a set"
bricks "$set11/v11" 4782114:brick:33 4782114:heights:18 47821:coarse:20 47821:coarseheights:21
for how in "" "--dry-run --public"; do
  # shellcheck disable=SC2086
  if publish11 $how; then fail "a set without a brick the bucket holds passed"; fi
  grep -q "the bucket has 2 objects of cells this folder does not hold" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bricks that would go"; }
done
[ "$(puts)" = "$n" ] || fail "uploaded before the refusal"
set11="$tmp/a set"
mv "$set11/v11/osm/13/4782114c.0000000000000031.top.m7p" "$tmp/kept"
if publish11; then fail "a listed picture that is missing passed"; fi
grep -q "lists a picture of level 13, 0000000000000031, that is not in" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing picture"; }
mv "$tmp/kept" "$set11/v11/osm/13/4782114c.0000000000000031.top.m7p"
mv "$set11/v11/osm/5/4784.top.m7l" "$tmp/kept"
if publish11; then fail "a folder without the pictures the bucket has passed"; fi
grep -q "the bucket has pictures of cell 4784" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bucket's pictures"; }
mv "$tmp/kept" "$set11/v11/osm/5/4784.top.m7l"
rm "$tmp/a set/v11/osm/9/"*
set11="$tmp/a set"
if publish11; then fail "a listed object that is missing passed"; fi
grep -q "is listed and not in" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing object"; }
cp "$set11/v11/osm/5/4784.list" "$set11/v11/osm/5/1314.list"
if publish11; then fail "a list the index does not name passed"; fi
grep -q "does not name the lists" "$tmp/out" || { cat "$tmp/out"; fail "no word of the list the index does not name"; }
rm "$set11/v11/osm/5/1314.list"
# (the real check, on a folder of another name)
mv "$set11/v11" "$set11/bricks"
if scripts/publish-world.sh --dry-run --public "$set11/bricks" > "$tmp/out" 2>&1; then fail "made-up objects passed the check"; fi
grep -q "$set11/bricks: .* faults" "$tmp/out" || { cat "$tmp/out"; fail "the check did not read the folder given"; }
pass "scene bricks: what the lists name, then licences, places, lists, index; a dry run without keys; a set that would drop a brick refused"

echo "PUBLISH TEST PASSED"
