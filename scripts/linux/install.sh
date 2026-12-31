#!/bin/sh
# Installs Whirl for the person who runs it, or takes it away again:
#   sh install.sh
#   sh install.sh --uninstall
# Settings and the log are left where they are. Nothing is started.
set -eu
die() {
  echo "$1" >&2
  exit 1
}
[ "$(id -u)" != 0 ] || die "Do not run this as root: it installs for one user. For all users, use the .deb or .rpm."
case ${HOME:-} in
  /?*) ;;
  *) die "HOME is not set." ;;
esac

id=io.github.akshit-bansal11.whirl
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
lib=$HOME/.local/lib/whirl
link=$HOME/.local/bin/whirl
case ${XDG_DATA_HOME:-} in
  /?*) share=$XDG_DATA_HOME ;;
  *) share=$HOME/.local/share ;;
esac
entry=$share/applications/$id.desktop
info=$share/metainfo/$id.metainfo.xml
files="whirl whirl-convert whirl-media libopenh264.so.8 LICENSE THIRD-PARTY-NOTICES.txt"
sizes="16 24 32 48 64 256"

caches() {
  if command -v update-desktop-database > /dev/null 2>&1; then
    update-desktop-database -q "$share/applications" || true
  fi
}

case ${1:-} in
  '') ;;
  --uninstall)
    # Each file by its name, and the link only when it points at this install.
    if [ -L "$link" ] && [ "$(readlink "$link")" = "$lib/whirl" ]; then
      rm -f -- "${HOME:?}/.local/bin/whirl"
    fi
    for file in $files; do
      rm -f -- "${HOME:?}/.local/lib/whirl/${file:?}"
    done
    [ ! -d "$lib" ] || rmdir -- "${HOME:?}/.local/lib/whirl" || echo "$lib holds other files and stays."
    rm -f -- "${share:?}/applications/${id:?}.desktop" "${share:?}/metainfo/${id:?}.metainfo.xml"
    for size in $sizes; do
      rm -f -- "${share:?}/icons/hicolor/${size:?}x${size:?}/apps/${id:?}.png"
    done
    caches
    echo "Whirl is removed. Your settings are kept. If Whirl is running, quit it from its tray icon."
    exit 0
    ;;
  *) die "Unknown option $1. Use no option, or --uninstall." ;;
esac

# The menu entry holds the program's full path in quotes; these characters would need escaping.
case $lib in
  *[\"\`\$\\%\&\|]*) die "The path of your home folder holds a character this script cannot write into the menu entry." ;;
esac
[ ! -e "$link" ] || [ -L "$link" ] || die "$link is there already and is not a link. Nothing was changed."

mkdir -p "$lib" "${link%/*}" "${entry%/*}" "${info%/*}"
# Each file is written beside the old one and moved over it: a running Whirl keeps the old one.
for file in $files; do
  cp "$here/lib/$file" "$lib/$file.new"
  mv -f "$lib/$file.new" "$lib/$file"
done
ln -sfn "$lib/whirl" "$link"
sed "s|^Exec=.*|Exec=\"$lib/whirl\"|" "$here/share/applications/$id.desktop" > "$entry"
cp "$here/share/metainfo/$id.metainfo.xml" "$info"
for size in $sizes; do
  icons=$share/icons/hicolor/${size}x$size/apps
  mkdir -p "$icons"
  cp "$here/share/icons/hicolor/${size}x$size/apps/$id.png" "$icons/"
done
caches
echo "Whirl is installed. Start it from your application menu. If it was running, quit it and start it again."
