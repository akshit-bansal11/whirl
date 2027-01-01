#!/usr/bin/env bash
# Makes the .deb, the .rpm and the .tar.gz from one staged folder.
#   scripts/linux/package.sh <stage> <out>
# <stage> holds whirl, whirl-convert, whirl-media, libopenh264.so.8, whirl-media-sources.zip and
# THIRD-PARTY-NOTICES.txt. <out> gets the three packages and SHA256SUMS, and on x64 the sources of
# whirl-media too: they are the same for both processors.
# Needs dpkg-deb, rpmbuild, objdump and python3.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
stage=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)

# The app's id: the name of its menu entry, its icon and its AppStream entry.
id=io.github.akshit-bansal11.whirl
version=$(cd "$root" && bash scripts/release.sh version)
date=$(sed -nE "s/^## \[${version//./\\.}\] - ([0-9-]+).*/\1/p" "$root/CHANGELOG.md")
[ -n "$date" ] || { echo "CHANGELOG.md has no date for $version"; exit 1; }
case $(uname -m) in
  x86_64) arch=x64 deb_arch=amd64 rpm_arch=x86_64 ;;
  aarch64) arch=arm64 deb_arch=arm64 rpm_arch=aarch64 ;;
  *) echo "unknown processor"; exit 1 ;;
esac
name=Whirl-$version-linux-$arch
work=$(mktemp -d)
tree=$work/root
lib=$tree/usr/lib/whirl
share=$tree/usr/share

# The program looks for whirl-convert and whirl-media beside itself, so they share a private
# folder. /usr/lib is where a distribution package keeps such programs; /opt is for add-ons that
# are not packaged.
install -d "$lib" "$tree/usr/bin" "$share/applications" "$share/metainfo"
programs=(whirl whirl-convert whirl-media libopenh264.so.8)
for program in "${programs[@]}"; do install -m 755 "$stage/$program" "$lib/"; done
install -m 644 "$root/LICENSE" "$stage/THIRD-PARTY-NOTICES.txt" "$lib/"
ln -s ../lib/whirl/whirl "$tree/usr/bin/whirl"
sed "s/@ID@/$id/g" "$here/whirl.desktop" > "$share/applications/$id.desktop"
sed "s/@ID@/$id/g; s/@VERSION@/$version/; s/@DATE@/$date/" "$here/metainfo.xml" > "$share/metainfo/$id.metainfo.xml"

# Every picture of the Windows app's icon, at its own size.
python3 -I - "$root/src-tauri/icons/icon.ico" "$share/icons/hicolor" "$id" <<'PY'
import os, struct, sys

data = open(sys.argv[1], "rb").read()
for i in range(struct.unpack_from("<H", data, 4)[0]):
    entry = data[6 + 16 * i : 22 + 16 * i]
    size, offset = struct.unpack_from("<II", entry, 8)
    png = data[offset : offset + size]
    if not png.startswith(b"\x89PNG"):
        sys.exit("a picture of the icon is not a PNG")
    side = entry[0] or 256
    folder = os.path.join(sys.argv[2], f"{side}x{side}", "apps")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, sys.argv[3] + ".png"), "wb") as out:
        out.write(png)
PY
chmod -R u=rwX,go=rX "$tree"

# What the programs need to start, read from the programs.
files=("${programs[@]/#/$lib/}")
glibc=$(objdump -T "${files[@]}" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/GLIBC_//' | sort -uV | tail -n 1)
needed=$(objdump -p "${files[@]}" | awk '$1 == "NEEDED" {print $2}' | sort -u)
echo "needs glibc $glibc and: ${needed//$'\n'/ }"
[ "$(printf '%s\n2.28\n' "$glibc" | sort -V | tail -n 1)" = 2.28 ] || { echo "newer than glibc 2.28"; exit 1; }
deb_depends="libc6 (>= $glibc)"
rpm_requires="Requires: libc.so.6(GLIBC_$glibc)(64bit)"
for library in $needed; do
  case $library in
    libc.so.6 | libm.so.6 | libdl.so.2 | libpthread.so.0 | librt.so.1 | ld-linux* | libopenh264.so.8) ;;
    libgcc_s.so.1)
      deb_depends+=", libgcc-s1 | libgcc1"
      rpm_requires+=$'\n'"Requires: libgcc_s.so.1()(64bit)"
      ;;
    *) echo "no package is named for $library"; exit 1 ;;
  esac
done

# .deb. xz: the oldest dpkg the program is for reads no zstd.
cp -a "$tree" "$work/deb"
install -d "$work/deb/DEBIAN"
cat > "$work/deb/DEBIAN/control" <<CONTROL
Package: whirl
Version: $version
Architecture: $deb_arch
Maintainer: akshit-bansal11 <akshit-bansal11@users.noreply.github.com>
Installed-Size: $(du -sk "$tree" | cut -f1)
Depends: $deb_depends
Recommends: poppler-utils, libcurl4 | libcurl4t64, xdg-desktop-portal, xdg-utils, fonts-dejavu-core | fonts-noto-core
Section: utils
Priority: optional
Homepage: https://github.com/akshit-bansal11/whirl
Description: A round menu at the mouse pointer
 Starts programs, runs actions and converts files.
CONTROL
chmod 755 "$work/deb" "$work/deb/DEBIAN"
dpkg-deb --root-owner-group -Zxz --build "$work/deb" "$out/$name.deb"

# .rpm, from the same folder. No maintainer scripts in either: both systems refresh their menu
# and icon caches by themselves.
cat > "$work/whirl.spec" <<SPEC
%define debug_package %{nil}
%define __os_install_post %{nil}
%define _build_id_links none
%define _binary_payload w7.xzdio
Name: whirl
Version: $version
Release: 1
Summary: A round menu at the mouse pointer
License: MIT AND LGPL-2.1-or-later AND BSD-2-Clause
URL: https://github.com/akshit-bansal11/whirl
AutoReqProv: no
$rpm_requires
Recommends: poppler-utils
Recommends: libcurl.so.4()(64bit)
Recommends: xdg-desktop-portal
Recommends: xdg-utils
Recommends: dejavu-sans-fonts

%description
Starts programs, runs actions and converts files.

%install
mkdir -p %{buildroot}
cp -a $tree/. %{buildroot}/

%files
/usr/bin/whirl
/usr/lib/whirl
/usr/share/applications/$id.desktop
/usr/share/metainfo/$id.metainfo.xml
/usr/share/icons/hicolor/*/apps/$id.png
SPEC
rpmbuild -bb --target "$rpm_arch" --define "_topdir $work/rpm" "$work/whirl.spec"
cp "$work"/rpm/RPMS/*/*.rpm "$out/$name.rpm"

# .tar.gz, for one user.
mkdir "$work/$name"
cp -a "$lib" "$work/$name/lib"
cp -a "$share" "$work/$name/share"
install -m 755 "$here/install.sh" "$work/$name/"
tar -C "$work" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"

sums=("$name.deb" "$name.rpm" "$name.tar.gz")
if [ "$arch" = x64 ]; then
  # The source of whirl-media and its libraries, which the LGPL asks for.
  cp "$stage/whirl-media-sources.zip" "$out/Whirl-$version-media-sources-linux.zip"
  sums+=("Whirl-$version-media-sources-linux.zip")
fi
(cd "$out" && sha256sum "${sums[@]}" > SHA256SUMS && sha256sum -c --strict SHA256SUMS)
