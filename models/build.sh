#!/bin/sh
# Build the cars from their sources with Blender.
#
#   models/build.sh [CAR...]    build the named cars (all of them without a name), and for a car
#                               the game has: its file into assets/models/ and its built.txt
#   models/build.sh --check     build every car into target/models/ only, and say which file of
#                               assets/models/ is not what its sources give now
#   models/build.sh --open CAR  build CAR and open its finished .blend in Blender (the one with
#                               the driver's markers, for a car that is driven)
#
# Run it from anywhere; it works in the repository's root. What is built goes to
# target/models/<car>/. built.txt, beside a car's scripts, lists the Blender that built it, every
# file its build depends on (`in`: this script, the car's scripts, the shared steps, the files
# it starts from) and the file the game reads (`out`), each with its SHA-256; a test holds the
# lines to the files (`cargo test -p m7-app built_txt`). All the named cars are built first: if
# any step fails, nothing is written into assets/models/ or models/cars/.
set -eu
cd "$(dirname "$0")/.."

WANT="5.3.1"
ALL="scheggia camoscio piera peperina paciosa bus codamozza lepre zeppa scatoletta"
BLENDER=${BLENDER:-blender}
BUILT=""    # the cars built in this run

sum() {
    [ -f "$1" ] || { echo "build.sh: no file $1" >&2; exit 1; }
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# Blender with nothing of the caller's environment but what it needs to start, and with its
# factory settings, so no preference or add-on of the user's has a part in a build.
b() {
    env -i PATH="$PATH" HOME="$HOME" "$BLENDER" -b --factory-startup --python-exit-code 1 "$@" >>"$LOG" 2>&1 ||
        { echo "build.sh: $CAR: a step failed, see $LOG" >&2; exit 1; }
}

# What the game reads of a car (under assets/models/), or nothing.
out_of() {
    case $1 in
        scheggia | camoscio | piera | peperina | paciosa | bus) echo "cars/$1.glb" ;;
        codamozza | lepre) echo "parked/$1.glb" ;;
    esac
}

# The files a car's build reads beside its own build/ folder and models/shared/.
reads() {
    case $1 in
        lepre | zeppa) echo "models/cars/paciosa/start.glb" ;;
        codamozza) echo "models/cars/codamozza/start.glb $(sources camoscio)" ;;
        scatoletta) echo "models/cars/codamozza/start.glb $(sources camoscio)" ;;
        *) echo "models/cars/$1/start.glb" ;;
    esac
}

# Every source of a car, sorted: its scripts, the shared steps, and what `reads` names.
sources() {
    { echo models/build.sh; ls models/cars/"$1"/build/*.py models/shared/*.py; reads "$1" | tr ' ' '\n'; } |
        LC_ALL=C sort -u
}

# Is $1 one of the cars?
known() {
    for k in $ALL; do [ "$k" = "$1" ] && return 0; done
    echo "build.sh: no car '$1' (the cars: $ALL)" >&2; exit 2
}

# Il Camoscio's finished file, for the cars that read it: built in this run, never an older one.
camoscio_first() {
    case " $BUILT " in *" camoscio "*) ;; *) build camoscio ;; esac
}

# Build one car into target/models/<car>/; the game's file, if it has one, is $T/game.glb.
build() {
    known "$1"
    case $1 in codamozza | scatoletta) camoscio_first ;; esac
    CAR=$1; K=models/cars/$CAR; T=target/models/$CAR; LOG=$T/build.log
    rm -rf "$T"; mkdir -p "$T"; : >"$LOG"
    # (The sources as they are when the build begins: a script changed while it runs shows.)
    for f in $(sources "$CAR"); do h=$(sum "$f"); echo "in   $h  $f" >>"$T/sources.txt"; done
    case $CAR in
        scheggia)
            b --python $K/build/001-build.py -- $K/start.glb $T
            cp $T/scheggia.glb $T/game.glb ;;
        camoscio)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/before-lever.blend --python $K/build/002-gear-lever.py -- $T/camoscio.blend $T/camoscio.glb -
            b $T/camoscio.blend --python $K/build/003-people.py -- $T/game.glb $T/people.blend ;;
        piera)
            b --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
            b $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
            b $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
            b $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
            b $T/piera.blend --python $K/build/006-people.py -- $T/people.glb $T/people.blend
            b $T/people.blend --python $K/build/005-game-export.py -- $T/game.glb ;;
        peperina)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/peperina.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        paciosa)
            b --python $K/build/001-build.py -- $K/start.glb $T
            b $T/paciosa.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        bus)
            b --python $K/build/001-build.py -- $K/start.glb $T/bus.blend
            b $T/bus.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        codamozza)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/codamozza.blend --python $K/build/002-parked-export.py -- $T/game.glb ;;
        lepre)
            b --python $K/build/001-build.py -- models/cars/paciosa/start.glb $T -
            b $T/lepre.blend --python $K/build/002-export.py
            b $T/lepre.blend --python $K/build/003-parked-export.py -- $T/game.glb ;;
        zeppa)
            b --python $K/build/001-build.py -- models/cars/paciosa/start.glb $T -
            b $T/zeppa.blend --python $K/build/002-export.py ;;
        scatoletta)
            b --python $K/build/001-build.py -- models/cars/codamozza/start.glb $T - ;;
    esac
    BUILT="$BUILT $CAR"
    echo "built $CAR in $T"
}

# The car's file into assets/models/ and its built.txt, after every build passed: both are
# made whole beside their places and then moved there.
keep() {
    CAR=$1; OUT=$(out_of "$CAR"); [ -n "$OUT" ] || return 0
    NEW=target/models/$CAR/built.txt
    echo "blender $HAVE" >"$NEW"
    cat "target/models/$CAR/sources.txt" >>"$NEW"
    h=$(sum "target/models/$CAR/game.glb"); echo "out  $h  assets/models/$OUT" >>"$NEW"
    cp "target/models/$CAR/game.glb" "assets/models/$OUT.new"
    mv "assets/models/$OUT.new" "assets/models/$OUT"
    cp "$NEW" "models/cars/$CAR/built.txt.new"
    mv "models/cars/$CAR/built.txt.new" "models/cars/$CAR/built.txt"
    echo "kept assets/models/$OUT and models/cars/$CAR/built.txt"
}

HAVE=$("$BLENDER" --version 2>/dev/null | sed -n '1s/^Blender //p' | cut -d' ' -f1)
[ -n "$HAVE" ] || { echo "build.sh: no Blender found (set BLENDER to its path)" >&2; exit 1; }
[ "$HAVE" = "$WANT" ] || echo "build.sh: Blender $HAVE, the cars were built with $WANT: the files may differ" >&2

case ${1:-} in
    --check)
        bad=0
        for c in $ALL; do
            build "$c"; OUT=$(out_of "$c"); [ -n "$OUT" ] || continue
            if cmp -s "target/models/$c/game.glb" "assets/models/$OUT"; then echo "same  assets/models/$OUT"
            else echo "DIFFERS  assets/models/$OUT from target/models/$c/game.glb"; bad=1; fi
        done
        exit $bad ;;
    --open)
        [ $# -eq 2 ] || { echo "build.sh --open CAR" >&2; exit 2; }
        build "$2"
        # (With the driver's markers: the people step's, or the car's own where one script does all.)
        OPEN=target/models/$2/people.blend; [ -f "$OPEN" ] || OPEN=target/models/$2/$2.blend
        exec "$BLENDER" "$OPEN" ;;
    -*) echo "build.sh: no option '$1' (--check, --open CAR)" >&2; exit 2 ;;
    *)
        [ $# -gt 0 ] || set -- $ALL
        for c in "$@"; do known "$c"; done
        for c in "$@"; do build "$c"; done
        for c in "$@"; do keep "$c"; done ;;
esac
