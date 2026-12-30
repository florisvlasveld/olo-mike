#!/bin/sh
# Installs Mike for Olo for this account: its program in PREFIX/bin, what
# that starts in PREFIX/lib/mike, and its desktop entry and its icon under
# PREFIX/share. PREFIX is ~/.local unless given. Run it from the unpacked
# folder:
#
#   ./install.sh [PREFIX]
#
# Each part goes in under a new name first and is then renamed over the old
# one. A Mike that is running sees that, and goes on as the new one once it
# has nothing to do.
set -eu
PREFIX=${1:-$HOME/.local}
case $PREFIX in /*) ;; *) PREFIX=$(pwd)/$PREFIX ;; esac
HERE=$(cd "$(dirname "$0")" && pwd)
ID=io.github.florisvlasveld.Mike
OLD=; [ -e "$PREFIX/bin/mike" ] && OLD=1
mkdir -p "$PREFIX/bin" "$PREFIX/lib" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/scalable/apps"
# (All of it is copied before anything is renamed: a disk that is full
# changes nothing.)
rm -rf "$PREFIX/lib/.mike.new" "$PREFIX/lib/.mike.old"
cp -R "$HERE/lib/mike" "$PREFIX/lib/.mike.new"
cp "$HERE/bin/mike" "$PREFIX/bin/.mike.new"
chmod 755 "$PREFIX/bin/.mike.new" "$PREFIX/lib/.mike.new/mike-core" "$PREFIX/lib/.mike.new/mike-overlay"
if [ -e "$PREFIX/lib/mike" ]; then mv "$PREFIX/lib/mike" "$PREFIX/lib/.mike.old"; fi
mv "$PREFIX/lib/.mike.new" "$PREFIX/lib/mike"
# (The icon before the entry that names it: who doesn't find it remembers
# that.)
cp "$HERE/share/icons/hicolor/scalable/apps/$ID.svg" "$PREFIX/share/icons/hicolor/scalable/apps/$ID.svg"
# (By its path: Olo's session has only Olo's own folder on PATH. And renamed
# too: Olo's programs read their list again when the folder changes, and not
# when a file in it does.)
sed "s|^Exec=mike|Exec=$PREFIX/bin/mike|" "$HERE/share/applications/$ID.desktop" > "$PREFIX/share/applications/.$ID.desktop.new"
mv -f "$PREFIX/share/applications/.$ID.desktop.new" "$PREFIX/share/applications/$ID.desktop"
# (Last: a Mike that runs sees it, and starts again as the new one.)
mv -f "$PREFIX/bin/.mike.new" "$PREFIX/bin/mike"
rm -rf "$PREFIX/lib/.mike.old"
echo "Mike is installed in $PREFIX ($(cat "$HERE/BUILT-FOR" 2> /dev/null || echo 'Olo release unknown'))."
if [ -n "$OLD" ]; then
    echo "A Mike that is open goes on as the new version once it has nothing to do."
fi
# (Which one it takes is Mike's to say: Carbon's do as well.)
DATA=${XDG_DATA_HOME:-$HOME/.local/share}
has() { ls "$DATA"/mike/models/$1 "$DATA"/carbon/models/$1 2> /dev/null | grep -q .; }
if { [ -z "${MIKE_STT_MODEL:-}" ] && ! has 'cohere-transcribe-*.gguf'; } || ! has 'silero-vad-*.gguf' || ! has 'sava-*.gguf'; then
    echo
    echo "Mike misses a speech model. README.md says how to get them (560 MB in all), under “The speech models”."
fi
echo
echo "Start it from Deskbar's Olo menu, under Other Applications, or run mike in Terminal."
