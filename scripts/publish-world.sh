#!/usr/bin/env bash
# Publish a baked world to its bucket (docs/world-publishing.md).
#
#   scripts/publish-world.sh [--dry-run] [--no-check] DIR
#                                              upload DIR/f1/ (as `7m --bake-world ...
#                                              --bake-out DIR` writes it)
#
# The bucket: Cloudflare R2, `rattonero-gt`, through its S3 endpoint (signing region
# `auto`), read by players at https://bricks.gt.rattonero.com (packaging/world.txt). Its
# public access (that address) and its CORS rules (GET and HEAD from any origin, ETag and
# Content-Length exposed) are set in Cloudflare's dashboard, not by this script.
#
# Publishing: the folder is checked first (`7m --check-world DIR`, unless --no-check). Then
# every object named by its checksum that the bucket does not hold yet is uploaded, children
# before parents (levels 15, 13, 11, 9), and each is read back through the public address
# and compared byte for byte, with its Cache-Control. Only when all of them are there are
# the licence and the directories (level 5, fixed names) uploaded and read back: a player
# sees the old world or the new one. An object the bucket already holds under the same name
# must have the same size, or the run stops. Nothing is deleted.
#
# --dry-run lists the bucket and says what would be uploaded; nothing is written.
#
# Credentials: R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY (an R2 API token's S3 key, with
# write access to the bucket). When they are not in the environment they are read from the
# file M7_WORLD_KEYS (default $HOME/dev/7m/.r2-upload.env): lines NAME=value, read as text
# (never run), on the uploading machine only, mode 600, never in git. The key goes to curl
# on its standard input, never on a command line, and is never printed.
#
# Environment (the defaults are the bucket above; the test sets its own):
#   M7_WORLD_BUCKET    the bucket's name (default rattonero-gt)
#   M7_WORLD_ENDPOINT  the S3 endpoint (requests go to ENDPOINT/BUCKET/KEY; default the
#                      account's R2 endpoint)
#   M7_WORLD_PUBLIC    where players read it (default https://bricks.gt.rattonero.com)
#   M7_WORLD_REGION    the signing region (default auto)
#   M7_WORLD_KEYS      the file the keys are read from when not in the environment
#   M7_BIN             the 7m binary for the check (default target/release/7m)
#   JOBS               uploads at once (default 8)
#
# Needs: bash, curl 7.75 or later (--aws-sigv4), xargs, shasum or sha256sum, md5 or md5sum.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD

die() { echo "publish-world: $*" >&2; exit 1; }

dry=0 check=1 dir=
for a in "$@"; do
  case "$a" in
    --dry-run) dry=1 ;;
    --no-check) check=0 ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 0 ;;
    -*) die "unknown option $a" ;;
    *) [ -z "$dir" ] || die "one folder only"; dir=$a ;;
  esac
done

export BUCKET=${M7_WORLD_BUCKET:-rattonero-gt}
export REGION=${M7_WORLD_REGION:-auto}
export ENDPOINT=${M7_WORLD_ENDPOINT:-https://7ad8be97d9e8197aa41097f9dfe2f775.r2.cloudflarestorage.com}
export PUBLIC=${M7_WORLD_PUBLIC:-https://bricks.gt.rattonero.com}

# The keys: from the environment, else from the keys file (NAME=value lines; an optional
# `export ` and quotes are allowed; nothing in it is run).
keys=${M7_WORLD_KEYS:-$HOME/dev/7m/.r2-upload.env}
key_from_file() { # NAME -> its value in the keys file, if any
  tr -d '\r' < "$keys" | sed -n "s/^[[:space:]]*\(export[[:space:]]\{1,\}\)\{0,1\}$1[[:space:]]*=[[:space:]]*//p" | tail -n 1 |
    sed -e 's/[[:space:]]*$//' -e 's/^"\(.*\)"$/\1/' -e "s/^'\(.*\)'\$/\1/"
}
if [ -z "${R2_ACCESS_KEY_ID:-}" ] || [ -z "${R2_SECRET_ACCESS_KEY:-}" ]; then
  [ -f "$keys" ] || die "R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY are not set, and there is no keys file $keys (set M7_WORLD_KEYS)"
  case "$(ls -l "$keys" | cut -c5-10)" in
    ------) ;;
    *) echo "publish-world: warning: $keys can be read by others (chmod 600 it)" >&2 ;;
  esac
  [ -n "${R2_ACCESS_KEY_ID:-}" ] || R2_ACCESS_KEY_ID=$(key_from_file R2_ACCESS_KEY_ID)
  [ -n "${R2_SECRET_ACCESS_KEY:-}" ] || R2_SECRET_ACCESS_KEY=$(key_from_file R2_SECRET_ACCESS_KEY)
  [ -n "$R2_ACCESS_KEY_ID" ] && [ -n "$R2_SECRET_ACCESS_KEY" ] || die "$keys holds no R2_ACCESS_KEY_ID or no R2_SECRET_ACCESS_KEY line"
fi
export R2_ACCESS_KEY_ID R2_SECRET_ACCESS_KEY

[ -n "$dir" ] || die "which folder? (see --help)"
dir=$(cd "$dir" && pwd)
[ -d "$dir/f1/5" ] || die "$dir/f1/5 not found: not a baked world"

if command -v sha256sum >/dev/null; then sha() { sha256sum "$1" | cut -c1-64; }; else sha() { shasum -a 256 "$1" | cut -c1-64; }; fi
if command -v md5sum >/dev/null; then md5() { md5sum "$1" | cut -c1-32; }; else md5() { command md5 -q "$1"; }; fi
size() { wc -c < "$1" | tr -d ' '; }
export -f sha md5 size

# Cache-Control of a key (packaging/world/cache-control.txt: the first matching pattern).
RULES=$(grep -v '^#' packaging/world/cache-control.txt | sed '/^ *$/d')
export RULES
cache_control() {
  local key=$1 pat rule
  while read -r pat rule; do
    # shellcheck disable=SC2254
    case "$key" in $pat) echo "$rule"; return ;; esac
  done <<< "$RULES"
  echo "no Cache-Control rule for $key" >&2
  return 1
}
export -f cache_control

# One signed S3 request: METHOD KEY_OR_QUERY [curl options...]. The key goes to curl on its
# standard input (a config line), never on a command line.
s3() {
  local method=$1 path=$2
  shift 2
  printf 'user = "%s:%s"\n' "$R2_ACCESS_KEY_ID" "$R2_SECRET_ACCESS_KEY" |
    curl -sS --fail-with-body --retry 3 --retry-all-errors --connect-timeout 10 --max-time 120 \
      -K - --aws-sigv4 "aws:amz:$REGION:s3" -X "$method" "$@" "$ENDPOINT/$BUCKET$path"
}
export -f s3

# Upload one object (KEY under the bucket, FILE) and read it back through the public
# address. Prints the key when done.
put() {
  local key=$1 file=$2 cc hdr got
  cc=$(cache_control "$key") || return 1
  if ! s3 PUT "/$key" -T "$file" -H "x-amz-content-sha256: $(sha "$file")" \
      -H "Cache-Control: $cc" -H "Content-Type: application/octet-stream" -o /dev/null; then
    echo "publish-world: $key: the upload failed" >&2
    return 1
  fi
  got=$(mktemp)
  hdr=$(mktemp)
  # (a fresh copy, past any cache between)
  if ! curl -sS --fail --retry 3 --retry-all-errors --connect-timeout 10 --max-time 120 \
      -H "Cache-Control: no-cache" -D "$hdr" -o "$got" "$PUBLIC/$key"; then
    rm -f "$got" "$hdr"
    echo "publish-world: $key: not readable at $PUBLIC/$key" >&2
    return 1
  fi
  if [ "$(sha "$got")" != "$(sha "$file")" ]; then
    rm -f "$got" "$hdr"
    echo "publish-world: $key: read back, the bytes differ" >&2
    return 1
  fi
  if ! tr -d '\r' < "$hdr" | grep -qi "^cache-control: $cc\$"; then
    echo "publish-world: $key: read back, Cache-Control is '$(tr -d '\r' < "$hdr" | sed -n 's/^[Cc]ache-[Cc]ontrol: //p')', not '$cc'" >&2
    rm -f "$got" "$hdr"
    return 1
  fi
  rm -f "$got" "$hdr"
  echo "$key"
}
export -f put

if [ "$check" = 1 ]; then
  bin=${M7_BIN:-$ROOT/target/release/7m}
  [ -x "$bin" ] || die "$bin not found: build it (cargo build --release) or set M7_BIN, or pass --no-check"
  echo "checking $dir"
  "$bin" --check-world "$dir" || die "the folder did not pass its check"
fi

# What the bucket holds: "key size etag" lines.
held=$(mktemp)
work=$(mktemp -d)
trap 'rm -rf "$held" "$work"' EXIT
token=
while :; do
  page=$(if [ -z "$token" ]; then
    s3 GET "" -G --data-urlencode "list-type=2" --data-urlencode "prefix=f1/" \
      -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  else
    s3 GET "" -G --data-urlencode "list-type=2" --data-urlencode "prefix=f1/" --data-urlencode "continuation-token=$token" \
      -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  fi) || die "cannot list the bucket $BUCKET at $ENDPOINT"
  flat=$(printf '%s' "$page" | tr -d '\r\n')
  # One <Contents> a line (sed with an escaped newline: bash's own ${x//...} takes minutes on
  # a page of 1,000 keys). ETags come quoted as &quot;, &#34; or ".
  printf '%s\n' "$flat" | sed 's/<Contents>/\
/g' |
    sed -n 's/.*<Key>\([^<]*\)<\/Key>.*<ETag>\([^<]*\)<\/ETag>.*<Size>\([0-9]*\)<\/Size>.*/\1 \3 \2/p' |
    sed 's/&quot;//g; s/&#34;//g; s/"//g' >> "$held"
  token=$(printf '%s' "$flat" | sed -n 's/.*<NextContinuationToken>\([^<]*\)<\/NextContinuationToken>.*/\1/p')
  [ -n "$token" ] || break
done
echo "the bucket holds $(wc -l < "$held" | tr -d ' ') objects under f1/"

# The held line of a key, if any.
held_line() { awk -v k="$1" '$1 == k { print; exit }' "$held"; }

# The objects to upload, children first; a held object of another size stops the run.
plan() { # LEVEL... -> "key<TAB>file" lines of what is not held
  local level f key line
  for level in "$@"; do
    [ -d "$dir/f1/$level" ] || continue
    for f in "$dir/f1/$level"/*; do
      key=f1/$level/${f##*/}
      line=$(held_line "$key")
      if [ -z "$line" ]; then
        printf '%s\t%s\n' "$key" "$f"
      elif [ "$(echo "$line" | cut -d' ' -f2)" != "$(size "$f")" ]; then
        echo "publish-world: $key is in the bucket with another size: stopping" >&2
        return 1
      fi
    done
  done
}
# Fixed names: uploaded when their bytes differ (the listing's ETag is the MD5 of a single
# upload).
fixed() { # KEY FILE
  local line
  line=$(held_line "$1")
  [ -n "$line" ] && [ "$(echo "$line" | cut -d' ' -f3)" = "$(md5 "$2")" ] || printf '%s\t%s\n' "$1" "$2"
}

plan 15 13 11 9 > "$work/objects" || die "the bucket does not match the folder"
{
  fixed f1/LICENCE.txt packaging/world/LICENCE.txt
  for f in "$dir"/f1/5/*; do fixed "f1/5/${f##*/}" "$f"; done
} > "$work/fixed"

count() { wc -l < "$1" | tr -d ' '; }
mb() { cut -f2 "$1" | while read -r f; do size "$f"; done | awk '{s += $1} END {printf "%.1f", s / 1e6}'; }
echo "to upload: $(count "$work/objects") objects ($(mb "$work/objects") MB), then $(count "$work/fixed") of the licence and the directories"
if [ "$dry" = 1 ]; then
  cat "$work/objects" "$work/fixed" | cut -f1
  echo "(dry run: nothing written)"
  exit 0
fi

# Children first, each level whole before its parents; then the fixed names.
for level in 15 13 11 9; do
  grep "^f1/$level/" "$work/objects" > "$work/level" || continue
  n=$(count "$work/level")
  tr '\t\n' '\0\0' < "$work/level" | xargs -0 -n 2 -P "${JOBS:-8}" bash -c 'put "$0" "$1"' > "$work/done" ||
    die "level $level: not every object went up and read back (see above); the directories were not touched"
  [ "$(count "$work/done")" = "$n" ] || die "level $level: $(count "$work/done") of $n read back"
  echo "level $level: $n objects up and read back"
done
if [ -s "$work/fixed" ]; then
  tr '\t\n' '\0\0' < "$work/fixed" | xargs -0 -n 2 -P 1 bash -c 'put "$0" "$1"' > "$work/done" ||
    die "the licence or a directory did not go up (see above)"
  echo "licence and directories: $(count "$work/done") up and read back"
fi
echo "published $dir to $PUBLIC/f1/"
