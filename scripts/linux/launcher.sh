#!/bin/sh
set -eu
umask 077
[ "$(uname -sm)" = "Linux x86_64" ] && [ "$(id -u)" != 0 ] || { echo "Run as a regular user on Linux x86_64." >&2; exit 1; }
base="${HOME:?}/.local/opt"
dir="$base/Arch-@SHA@"
if [ ! -d "$dir" ]; then
    mkdir -p "$base"
    tmp=$(mktemp -d "$base/.arch.XXXXXXXX")
    trap 'rm -rf -- "$tmp"' EXIT
    tail -c @SIZE@ -- "$0" > "$tmp/app.tar.gz"
    printf '%s  %s\n' '@SHA@' "$tmp/app.tar.gz" | sha256sum -c --status -
    tar -xzf "$tmp/app.tar.gz" -C "$tmp"
    mv -T "$tmp/Arch-Linux" "$dir"
    rm -f "$tmp/app.tar.gz"
    rmdir "$tmp"
    trap - EXIT
fi
cd "$dir"
printf '%s  SHA256SUMS\n' '@MANIFEST@' | sha256sum -c --status -
sha256sum -c SHA256SUMS --quiet
if [ "$#" -eq 0 ]; then set -- --studio; fi
exec python3 -I -B ./arch.py "$@"
exit 1
