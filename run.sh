#!/bin/sh
# Launch Age of Rust, rebuilding only if the source actually changed.
# Usage: ./run.sh          (release build, smooth)
#        ./run.sh --debug  (debug build, compiles in ~2s while developing)
set -e
cd "$(dirname "$0")"

PROFILE=release
if [ "$1" = "--debug" ]; then PROFILE=debug; shift; fi
BIN="target/$PROFILE/aoe"

needs_build() {
    [ -x "$BIN" ] || return 0
    [ -n "$(find src Cargo.toml Cargo.lock -newer "$BIN" -print -quit 2>/dev/null)" ]
}

if needs_build; then
    echo "building ($PROFILE)…"
    if [ "$PROFILE" = release ]; then
        cargo build --release
    else
        cargo build
    fi
fi

exec "$BIN" "$@"
