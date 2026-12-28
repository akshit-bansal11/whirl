#!/usr/bin/env bash
# Cross-builds whirl-media.exe (FFmpeg, unmodified) for Windows x64 on Ubuntu.
#   media-build/build.sh <work dir> <output dir>
# Sources are pinned in urls.txt and checked against sources.sha256.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1" "$2"
work=$(cd "$1" && pwd)
out=$(cd "$2" && pwd)
prefix=$work/prefix
host=x86_64-w64-mingw32
jobs=$(nproc)
mkdir -p "$work/src" "$prefix/include" "$prefix/lib/pkgconfig"

cd "$work/src"
while read -r name url; do
  curl -sSfL --retry 5 --retry-all-errors -o "$name" "$url"
done < "$here/urls.txt"
sha256sum --strict -c "$here/sources.sha256"

# The FFmpeg release also carries a signature by the project's release key.
curl -sSfL --retry 5 -o ffmpeg.asc https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.asc
export GNUPGHOME=$work/gpg
mkdir -m 700 -p "$GNUPGHOME"
gpg -q --import "$here/ffmpeg-signing-key.asc"
gpg --status-fd 1 --verify ffmpeg.asc ffmpeg-9.1.tar.xz |
  grep -q '^\[GNUPG:\] VALIDSIG FCF986EA15E6E293A5644F10B4322F04D67658D8 '
echo "FFmpeg signature verified."

for f in *.tar.*; do tar xf "$f"; done

export CFLAGS="-Os -ffunction-sections -fdata-sections"
export PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig
auto() { ./configure --host=$host --prefix="$prefix" --enable-static --disable-shared "$@" && make -j"$jobs" && make install; }

(cd zlib-*/ && make -f win32/Makefile.gcc PREFIX=$host- CFLAGS="$CFLAGS" -j"$jobs" libz.a &&
  cp zlib.h zconf.h "$prefix/include/" && cp libz.a "$prefix/lib/")
(cd lame-*/ && auto --disable-frontend --disable-decoder)
(cd opus-*/ && auto --disable-doc --disable-extra-programs --disable-stack-protector)
(cd libwebp-*/ && auto --enable-libwebpmux --disable-libwebpdemux)
(cd libvpx-*/ && CROSS=$host- ./configure --target=x86_64-win64-gcc --prefix="$prefix" --as=nasm \
  --enable-static --disable-shared --disable-examples --disable-tools --disable-docs --disable-unit-tests \
  --disable-vp8 --disable-vp9-decoder --enable-small --extra-cflags="-ffunction-sections -fdata-sections" &&
  make -j"$jobs" && make install)

cat > "$work/cross.txt" <<CROSS
[binaries]
c = '$host-gcc'
ar = '$host-ar'
strip = '$host-strip'
windres = '$host-windres'
nasm = 'nasm'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
CROSS
(cd dav1d-*/ && CFLAGS="-ffunction-sections -fdata-sections" meson setup build --cross-file "$work/cross.txt" \
  --prefix="$prefix" --libdir=lib --default-library=static --buildtype=minsize \
  -Denable_tools=false -Denable_tests=false && ninja -C build install)

cd ffmpeg-*/
mapfile -t flags < <(tr -d '\r' < "$here/configure.txt")
./configure "${flags[@]}" --cross-prefix=$host- --pkg-config=pkg-config --pkg-config-flags=--static \
  --extra-cflags="-I$prefix/include -ffunction-sections -fdata-sections" \
  --extra-ldflags="-L$prefix/lib -static -Wl,--gc-sections" \
  --extra-ldexeflags="-Wl,-Map,$work/link.map" || { tail -60 ffbuild/config.log; exit 1; }

# configure passes over a misspelt component in silence, so each one asked for is looked up.
missing=0
for flag in "${flags[@]}"; do
  [[ $flag =~ ^--enable-(demuxer|muxer|parser|decoder|encoder|bsf|filter|protocol)=(.*)$ ]] || continue
  kind=${BASH_REMATCH[1]^^}
  IFS=, read -ra names <<<"${BASH_REMATCH[2]}"
  for name in "${names[@]}"; do
    grep -qx "#define CONFIG_${name^^}_${kind} 1" config_components.h ||
      { echo "not built: $kind $name"; missing=1; }
  done
done
[ "$missing" = 0 ]

make -j"$jobs"
cp ffmpeg.exe "$out/whirl-media.exe"
$host-strip --strip-all "$out/whirl-media.exe"

# Nothing but Windows' own DLLs may be needed.
$host-objdump -p "$out/whirl-media.exe" | grep 'DLL Name' | tee "$out/dlls.txt"
if grep -qiE 'libwinpthread|libgcc|libstdc|zlib1|libz\b' "$out/dlls.txt"; then echo "not static"; exit 1; fi
# The program itself is asked what it can open: no reader that opens other files, no device, and
# no protocol but local files and pipes.
export WINEDEBUG=-all WINEPREFIX=$work/wine
wine=$(command -v wine64 || command -v wine || echo /usr/lib/wine/wine64)
ask() { "$wine" "$out/whirl-media.exe" -hide_banner "$1" 2>/dev/null | tr -d '\r'; }
demuxers=$(ask -demuxers | awk 'on { print $2 } /---/ { on = 1 }' | tr ',' '\n')
devices=$(ask -devices | awk 'on { print $2 } /---/ { on = 1 }')
protocols=$(ask -protocols | sed -n 's/^  //p' | sort -u)
# An empty answer would prove nothing.
grep -qx matroska <<<"$demuxers"
grep -qx file <<<"$protocols"
if grep -xE 'concat|concatf|hls|dash|imf|sdp|rtsp|tee|lavfi' <<<"$demuxers"; then exit 1; fi
if [ -n "$devices" ]; then echo "devices: $devices"; exit 1; fi
if grep -vxE 'file|pipe' <<<"$protocols"; then exit 1; fi

python3 -I "$here/sizes.py" "$work/link.map" "$out/whirl-media.exe" | tee "$out/sizes.txt"
