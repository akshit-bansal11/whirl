#!/usr/bin/env bash
# Builds whirl-media, our trimmed FFmpeg (unmodified).
#   media-build/build.sh <target> <work dir> <output dir>
# Targets: windows-x64 (cross-built on Ubuntu, then checked under Wine), linux-x64 and linux-arm64
# (natively, in a container with the oldest glibc), macos-arm64 and macos-x64 (on an arm64 Mac).
# Sources are pinned in urls.txt and checked against sources.sha256. configure.txt is what every
# system gets; configure-<system>.txt is what differs.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
target=$1
case $target in
  windows-x64 | linux-x64 | macos-x64) ffarch=x86_64 ;;
  linux-arm64) ffarch=aarch64 ;;
  macos-arm64) ffarch=arm64 ;;
  *) echo "unknown target: $target"; exit 1 ;;
esac
os=${target%-*}
mkdir -p "$2" "$3"
work=$(cd "$2" && pwd)
out=$(cd "$3" && pwd)
prefix=$work/prefix
jobs=$(getconf _NPROCESSORS_ONLN)
host=x86_64-w64-mingw32
program=whirl-media
strip=strip
sha256=(sha256sum)
autohost=()
case $target in
  windows-x64)
    program=whirl-media.exe
    strip=$host-strip
    autohost=(--host=$host)
    vpx=(--target=x86_64-win64-gcc --as=nasm)
    ;;
  linux-x64) vpx=(--target=x86_64-linux-gcc --as=nasm) ;;
  linux-arm64) vpx=(--target=arm64-linux-gcc) ;;
  macos-*)
    export MACOSX_DEPLOYMENT_TARGET=11.0
    sha256=(shasum -a 256)
    export CC="clang -arch $ffarch" CXX="clang++ -arch $ffarch"
    if [ "$target" = macos-x64 ]; then
      autohost=(--host=x86_64-apple-darwin)
      vpx=(--target=x86_64-darwin20-gcc --as=nasm)
    else
      vpx=(--target=arm64-darwin20-gcc)
    fi
    ;;
esac
mkdir -p "$work/src" "$prefix/include" "$prefix/lib/pkgconfig"

cd "$work/src"
fetch=(curl -sSfL --retry 5 --retry-delay 3)
# The curl of the oldest Linux does not know this one.
! curl --retry-all-errors --version > /dev/null 2>&1 || fetch+=(--retry-all-errors)
fetched=()
while read -r name url systems <&3; do
  [[ -z $systems || ,$systems, == *,$os,* ]] || continue
  "${fetch[@]}" -o "$name" "$url"
  # A file without a line in sources.sha256 stops the build here.
  grep -F "  $name" "$here/sources.sha256" | "${sha256[@]}" --strict -c -
  fetched+=("$name")
done 3< "$here/urls.txt"

# The FFmpeg release also carries a signature by the project's release key.
"${fetch[@]}" -o ffmpeg.asc https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.asc
export GNUPGHOME=$work/gpg
mkdir -m 700 -p "$GNUPGHOME"
gpg -q --import "$here/ffmpeg-signing-key.asc"
gpg --status-fd 1 --verify ffmpeg.asc ffmpeg-9.1.tar.xz |
  grep -q '^\[GNUPG:\] VALIDSIG FCF986EA15E6E293A5644F10B4322F04D67658D8 '
echo "FFmpeg signature verified."

for f in "${fetched[@]}"; do tar xf "$f"; done

export CFLAGS="-Os -ffunction-sections -fdata-sections"
export PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig
auto() {
  ./configure ${autohost[@]+"${autohost[@]}"} --prefix="$prefix" --enable-static --disable-shared "$@" &&
    make -j"$jobs" && make install
}

# macOS has its own zlib.
case $os in
  windows)
    (cd zlib-*/ && make -f win32/Makefile.gcc PREFIX=$host- CFLAGS="$CFLAGS" -j"$jobs" libz.a &&
      cp zlib.h zconf.h "$prefix/include/" && cp libz.a "$prefix/lib/")
    ;;
  linux) (cd zlib-*/ && ./configure --prefix="$prefix" --static && make -j"$jobs" && make install) ;;
  # The old configure scripts of ogg and vorbis pass a linker flag Apple removed.
  macos) sed -i '' 's/-force_cpusubtype_ALL//g' libogg-*/configure libvorbis-*/configure ;;
esac
(cd lame-*/ && auto --disable-frontend --disable-decoder)
opus=(--disable-doc --disable-extra-programs)
[ "$os" != windows ] || opus+=(--disable-stack-protector)
(cd opus-*/ && auto "${opus[@]}")
(cd libogg-*/ && auto)
(cd libvorbis-*/ && auto --with-ogg="$prefix" --disable-oggtest --disable-docs --disable-examples)
(cd libwebp-*/ && auto --enable-libwebpmux --disable-libwebpdemux)
(cd libvpx-*/ && { [ "$os" != windows ] || export CROSS=$host-; } &&
  ./configure "${vpx[@]}" --prefix="$prefix" \
    --enable-static --disable-shared --disable-examples --disable-tools --disable-docs --disable-unit-tests \
    --disable-vp8 --disable-vp9-decoder --enable-small --extra-cflags="-ffunction-sections -fdata-sections" &&
  make -j"$jobs" && make install)

# The stand-in for Cisco's OpenH264: the same names, and every encoder it is asked for fails.
# It lies beside the program; Cisco's binary, fetched by the user, is found before it.
if [ "$os" = linux ]; then
  (cd noopenh264-*/ &&
    g++ -shared -fPIC -Os -fno-exceptions -fno-rtti -nostdlib -s -Wl,-soname,libopenh264.so.8 \
      -Icodec/api/wels codec/encoder/plus/src/*.cpp codec/decoder/plus/src/*.cpp \
      -o "$prefix/lib/libopenh264.so.8" &&
    mkdir -p "$prefix/include/wels" && cp codec/api/wels/*.h "$prefix/include/wels/")
  ln -sf libopenh264.so.8 "$prefix/lib/libopenh264.so"
  cat > "$prefix/lib/pkgconfig/openh264.pc" <<PC
Name: openh264
Description: stand-in for OpenH264
Version: 2.6.0
Libs: -L$prefix/lib -lopenh264
Cflags: -I$prefix/include
PC
fi

meson=()
if [ "$os" = windows ]; then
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
  meson=(--cross-file "$work/cross.txt")
elif [ "$target" = macos-x64 ]; then
  cat > "$work/cross.txt" <<CROSS
[binaries]
c = ['clang', '-arch', 'x86_64']
ar = 'ar'
strip = 'strip'
nasm = 'nasm'
[host_machine]
system = 'darwin'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
CROSS
  meson=(--cross-file "$work/cross.txt")
fi
(cd dav1d-*/ && CFLAGS="-ffunction-sections -fdata-sections" meson setup build ${meson[@]+"${meson[@]}"} \
  --prefix="$prefix" --libdir=lib --default-library=static --buildtype=minsize \
  -Denable_tools=false -Denable_tests=false && ninja -C build install)

cd ffmpeg-*/
mapfile -t flags < <(awk -f "$here/merge.awk" "$here/configure-$os.txt" "$here/configure.txt")
flags=("${flags[@]/ARCH/$ffarch}")
case $os in
  windows)
    system=(--cross-prefix=$host- --pkg-config=pkg-config)
    ldflags="-L$prefix/lib -static -Wl,--gc-sections"
    ;;
  linux)
    # Read by the linker itself from a file, so no shell or make sees the dollar sign.
    echo '-rpath \$ORIGIN --enable-new-dtags' > "$work/rpath.args"
    system=(--pkg-config=pkg-config)
    ldflags="-L$prefix/lib -Wl,--gc-sections -Wl,@$work/rpath.args"
    ;;
  macos)
    system=(--cc="$CC" --pkg-config=pkg-config)
    [ "$target" != macos-x64 ] || system+=(--enable-cross-compile)
    ldflags="-L$prefix/lib -Wl,-dead_strip"
    ;;
esac
map=()
[ "$os" = macos ] || map=(--extra-ldexeflags="-Wl,-Map,$work/link.map")
./configure "${flags[@]}" "${system[@]}" --pkg-config-flags=--static \
  --extra-cflags="-I$prefix/include -ffunction-sections -fdata-sections" \
  --extra-ldflags="$ldflags" ${map[@]+"${map[@]}"} || { tail -60 ffbuild/config.log; exit 1; }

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
cp "ffmpeg${program#whirl-media}" "$out/$program"

case $os in
  windows)
    $strip --strip-all "$out/$program"
    # Nothing but Windows' own DLLs may be needed.
    $host-objdump -p "$out/$program" | grep 'DLL Name' | tee "$out/dlls.txt"
    if grep -qiE 'libwinpthread|libgcc|libstdc|zlib1|libz\b' "$out/dlls.txt"; then echo "not static"; exit 1; fi
    WINEDEBUG=-all WINEPREFIX=$work/wine bash "$here/check.sh" "$out/$program" \
      "$(command -v wine64 || command -v wine || echo /usr/lib/wine/wine64)"
    ;;
  linux)
    $strip --strip-all "$out/$program"
    cp "$prefix/lib/libopenh264.so.8" "$here/openh264-licence.txt" "$out/"
    # Nothing but glibc may be needed, and the stand-in that is shipped beside the program.
    readelf -d "$out/$program" "$out/libopenh264.so.8" |
      grep -E 'File:|NEEDED|RUNPATH|RPATH' | tee "$out/needed.txt"
    if grep NEEDED "$out/needed.txt" |
      grep -vE '\[(lib(c|m|dl|rt|pthread)\.so\.[0-9]+|ld-linux[^]]*|libopenh264\.so\.8)\]'; then
      echo "not static"; exit 1
    fi
    grep -qF 'runpath: [$ORIGIN]' "$out/needed.txt"
    ;;
  macos)
    $strip "$out/$program"
    # Ad hoc: a signature without a certificate, which Apple silicon asks of every program.
    codesign --force --sign - "$out/$program"
    codesign --verify --strict "$out/$program"
    [ "$(lipo -archs "$out/$program")" = "$ffarch" ]
    vtool -show-build "$out/$program" | grep -E 'minos 11\.0$'
    otool -L "$out/$program" | tee "$out/needed.txt"
    if tail -n +2 "$out/needed.txt" | grep -vE '^[[:space:]]+(/usr/lib/|/System/Library/)'; then
      echo "needs more than the system"; exit 1
    fi
    ;;
esac

# The sources of what was just built, exactly as fetched, with the build recipe: releases carry it.
rm -f "$out/whirl-media-sources.zip"
(cd "$work/src" && zip -q -0 "$out/whirl-media-sources.zip" "${fetched[@]}")
(cd "$here/.." && zip -q -r "$out/whirl-media-sources.zip" "$(basename "$here")")
unzip -l "$out/whirl-media-sources.zip"

if [ "$os" = macos ]; then
  echo "$program: $(wc -c < "$out/$program") bytes" | tee "$out/sizes.txt"
else
  python3 -I "$here/sizes.py" "$work/link.map" "$out/$program" | tee "$out/sizes.txt"
fi
