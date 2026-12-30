#!/bin/sh
# Takes away what install.sh put in PREFIX (~/.local unless given). Quit Mike
# first.
#
#   ./uninstall.sh [PREFIX]
#
# Your settings, the speech model, and what Mike wrote down of what you said
# stay.
set -eu
PREFIX=${1:-$HOME/.local}
case $PREFIX in /*) ;; *) PREFIX=$(pwd)/$PREFIX ;; esac
ID=io.github.florisvlasveld.Mike
rm -f "$PREFIX/bin/mike" \
    "$PREFIX/share/applications/$ID.desktop" \
    "$PREFIX/share/icons/hicolor/scalable/apps/$ID.svg"
rm -rf "$PREFIX/lib/mike"
# (What it knew about newer versions.)
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/mike"
rm -f "$STATE/updates.json" "$STATE/updates.lock" "$STATE/install.lock"
echo "Mike is removed from $PREFIX."
for d in "${XDG_CONFIG_HOME:-$HOME/.config}/mike" "${XDG_DATA_HOME:-$HOME/.local/share}/mike" "$STATE"; do
    if [ -d "$d" ]; then echo "Still there, for if you install it again: $d"; fi
done
