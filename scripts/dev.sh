#!/usr/bin/env sh
set -eu

profile=debug
no_start=0

for arg in "$@"; do
    case "$arg" in
        --release) profile=release ;;
        --no-start) no_start=1 ;;
        *) echo "usage: $0 [--release] [--no-start]" >&2; exit 1 ;;
    esac
done

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
bin="$root/target/$profile"
cli="$bin/spicetify"

if [ -x "$cli" ]; then
    "$cli" daemon stop >/dev/null 2>&1 || true
else
    pkill -x spicetify-daemon 2>/dev/null || true
fi

if [ "$profile" = release ]; then
    (cd "$root" && cargo build --release)
else
    (cd "$root" && cargo build)
fi

if [ "$no_start" -eq 0 ]; then
    "$cli" daemon start
    echo "daemon dev loop ready ($profile)"
fi
