#!/usr/bin/env bash
# Asks the finished program what it can open, and under which licence it is. On Linux and macOS it
# then makes and reads back every format the converter writes, and prints size and start time.
# Every system, Windows too, has to read all pictures of an animated GIF. On Linux, what H.264 does
# depends on the glibc this runs on, so it is run on the oldest and on a new one.
#   media-build/check.sh <whirl-media> [wine]
# No reader that opens other files, no device, no protocol but local files and pipes.
set -euo pipefail
exe=$1
name=$(basename "$exe")
ask() { ${2:-} "$exe" -hide_banner "$1" 2>/dev/null | tr -d '\r'; }
wine=${2:-}
demuxers=$(ask -demuxers "$wine" | awk 'on { print $2 } /---/ { on = 1 }' | tr ',' '\n')
devices=$(ask -devices "$wine" | awk 'on { print $2 } /---/ { on = 1 }')
protocols=$(ask -protocols "$wine" | sed -n 's/^  //p' | sort -u)
version=$(ask -version "$wine")
licence=$(ask -L "$wine")
# An empty answer would prove nothing.
grep -qx matroska <<<"$demuxers"
grep -qx file <<<"$protocols"
grep -q '^configuration: ' <<<"$version"
if grep -xE 'concat|concatf|hls|dash|imf|sdp|rtsp|tee|lavfi' <<<"$demuxers"; then exit 1; fi
if [ -n "$devices" ]; then echo "devices: $devices"; exit 1; fi
if grep -vxE 'file|pipe' <<<"$protocols"; then exit 1; fi
if grep -E -- '--enable-(gpl|nonfree|version3)' <<<"$version"; then exit 1; fi
grep -q 'GNU Lesser General Public' <<<"$licence"
grep -q 'version 2.1 of the License' <<<"$licence"
echo "$name: demuxers, devices, protocols and licence are as they should be."

exe=$(cd "$(dirname "$exe")" && pwd)/$name
work=$(mktemp -d)
cd "$work"
run() { $wine "$exe" -hide_banner -nostdin -loglevel error -y "$@"; }

# The GIF demuxer hands over blocks of bytes: only a parser cuts them into pictures.
run -filter_complex 'testsrc2=s=64x64:r=10:d=1[v]' -map '[v]' -c:v gif moving.gif
mkdir gif
run -i moving.gif -fps_mode passthrough -c:v png -f image2 gif/%03d.png
pictures=$(($(ls gif | wc -l)))
[ "$pictures" = 10 ] || { echo "failed: $pictures of 10 pictures read from an animated GIF"; exit 1; }
echo "ok: all 10 pictures of an animated GIF are read"
# The Windows program's encoders are Windows' own; the converter's tests run it there.
[[ $name != *.exe ]] || exit 0

# <output> <arguments>: writes the file, then reads all of it back.
make_file() {
  local out=$1
  shift
  # Subtitles are read back as they are; FFmpeg reads no animated WEBP.
  case $out in
    animation.webp) back=(true) ;;
    *.vtt | *.ass) back=(run -i "$out" -map 0 -c copy -f null -) ;;
    *) back=(run -i "$out" -f null -) ;;
  esac
  if ! { run "$@" "$out" && [ -s "$out" ] && "${back[@]}"; }; then
    echo "failed: $out"
    exit 1
  fi
  echo "ok: $out, $(wc -c < "$out" | tr -d ' ') bytes"
}
picture=(-filter_complex 'testsrc2=s=320x240:r=30:d=1[v]' -map '[v]')
both=(-filter_complex 'testsrc2=s=320x240:r=30:d=1[v];sine=d=1[a]' -map '[v]' -map '[a]')

make_file source.mp4 "${both[@]}" -c:v mpeg4 -c:a aac
for format in mp3:libmp3lame wav:pcm_s16le aiff:pcm_s16be flac:flac ogg:libvorbis opus:libopus m4a:aac; do
  make_file "sound.${format%:*}" -i source.mp4 -vn -c:a "${format#*:}"
done
make_file lossless.m4a -i source.mp4 -vn -c:a alac
make_file ringtone.m4r -i source.mp4 -vn -c:a aac -f ipod
make_file video.webm -i source.mp4 -c:v libvpx-vp9 -deadline good -cpu-used 5 -row-mt 1 -c:a libopus
make_file video.mkv -i source.mp4 -c copy
make_file video.mov -i source.mp4 -c:v mpeg4 -c:a aac
make_file video.avi -i source.mp4 -c:v mpeg4 -c:a libmp3lame
make_file mpeg2.mkv -i source.mp4 -c:v mpeg2video -c:a ac3
make_file animation.gif "${picture[@]}" -c:v gif
make_file animation.webp "${picture[@]}" -c:v libwebp_anim -loop 0
make_file animation.png "${picture[@]}" -c:v apng -f apng
for format in png:png jpg:mjpeg bmp:bmp tiff:tiff jp2:jpeg2000 tga:targa qoi:qoi webp:libwebp; do
  make_file "still.${format%:*}" "${picture[@]}" -frames:v 1 -c:v "${format#*:}" -update 1
done
printf '1\n00:00:00,000 --> 00:00:01,000\nWhirl\n' > text.srt
make_file text.vtt -i text.srt
make_file text.ass -i text.srt

# Pictures as the converter hands them over on Linux and macOS: in on stdin, out on stdout.
# <input> <output> <input options> -- <output options>
piped() {
  local in=$1 out=$2 before=()
  shift 2
  while [ "$1" != -- ]; do before+=("$1"); shift; done
  shift
  "$exe" -hide_banner -loglevel error -protocol_whitelist pipe "${before[@]}" -i pipe:0 "$@" \
    -f image2pipe pipe:1 < "$in" > "$out" && [ -s "$out" ]
}
# The width and height of a PNG, as hex.
sides() { od -An -tx1 -j16 -N8 "$1" | tr -d ' \n'; }
for compression in raw deflate lzw; do
  piped still.png "$compression.tiff" -f png_pipe -- -c:v tiff -compression_algo "$compression"
  piped "$compression.tiff" back.png -f tiff_pipe -frame_size "$(($(wc -c < "$compression.tiff")))" \
    -- -frames:v 1 -c:v png
  [ "$(sides back.png)" = "$(sides still.png)" ]
  echo "ok: TIFF, $compression, written to and read from a pipe"
done
for format in jpg:jpeg_pipe bmp:bmp_pipe; do
  piped "still.${format%:*}" back.png -f "${format#*:}" -- -frames:v 1 -c:v png
  [ "$(sides back.png)" = "$(sides still.png)" ]
  echo "ok: ${format%:*} read from a pipe"
done

# An icon of two sizes, put together here: the program writes none. The larger one is to be read.
# <number> <bytes>: little-endian.
le() {
  local n=$1 i
  for ((i = 0; i < $2; i++)); do
    printf "\\$(printf '%03o' $((n & 255)))"
    n=$((n >> 8))
  done
}
icon() {
  local small=$(($(wc -c < "$1"))) large=$(($(wc -c < "$2")))
  le 0 2; le 1 2; le 2 2
  le 16 1; le 16 1; le 0 2; le 1 2; le 32 2; le "$small" 4; le 38 4
  le 0 1; le 0 1; le 0 2; le 1 2; le 32 2; le "$large" 4; le $((38 + small)) 4
  cat "$1" "$2"
}
# <side> <output> [encoder options]
square() {
  local side=$1 out=$2
  shift 2
  run -filter_complex "testsrc2=s=${side}x$side:d=1[v]" -map '[v]' -frames:v 1 -c:v png -pix_fmt rgba \
    "$@" -update 1 "$out"
}
square 16 16.png
square 256 256.png
square 256 loose.png -compression_level 0
icon 16.png 256.png > small.ico
icon 16.png loose.png > large.ico
piped small.ico back.png -f ico -- -frames:v 1 -c:v png
[ "$(sides back.png)" = 0000010000000100 ]
run -f ico -i large.ico -frames:v 1 -c:v png -update 1 back.png
[ "$(sides back.png)" = 0000010000000100 ]
echo "ok: the larger picture of an icon, from a pipe and from a file"
# One larger than the pipe's buffer, though the demuxer goes back to the first picture.
piped large.ico piped.png -f ico -- -frames:v 1 -c:v png
[ "$(sides piped.png)" = 0000010000000100 ]
echo "ok: an icon of $(($(wc -c < large.ico))) bytes is read from a pipe"

echo "$name: $(wc -c < "$exe" | tr -d ' ') bytes"
TIMEFORMAT='20 starts took %R s'
time (for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do "$exe" -version > /dev/null; done)

case $(uname -s) in
  Darwin)
    make_file h264.mp4 -i source.mp4 -c:v h264_videotoolbox -allow_sw 1 -b:v 1M -c:a copy
    make_file hevc.mp4 -i source.mp4 -c:v hevc_videotoolbox -allow_sw 1 -b:v 1M -tag:v hvc1 -c:a copy
    ;;
  Linux)
    # With only the stand-in beside the program there is no H.264, and it says so.
    # <log> <command>: it has to fail, and by itself, not by a signal.
    fails() {
      local log=$1 code=0
      shift
      "$@" 2> "$log" || code=$?
      cat "$log"
      # 126 and 127: not started. 129 to 159: killed by a signal. FFmpeg's own errors can be higher.
      if [ "$code" = 0 ] || [ "$code" = 126 ] || [ "$code" = 127 ] || { [ "$code" -gt 128 ] && [ "$code" -lt 160 ]; }; then
        echo "failed: exit code $code"
        exit 1
      fi
      echo "exit code $code"
    }
    h264=(-i source.mp4 -c:v libopenh264 -b:v 1M -c:a copy)
    fails stub.log run "${h264[@]}" none.mp4
    grep -q '\] Unable to create encoder' stub.log
    echo "ok: no H.264 without Cisco's library"
    # Cisco's binary, as a user would add it: a folder of its own, named in LD_LIBRARY_PATH.
    # Fetched here for this test only; it is never packed or shipped.
    case $(uname -m) in
      x86_64) cisco=linux64 sum=27ab53323c110b76214c1c72222f459d17febbcd1e252136cadc292b0308d75b ;;
      aarch64) cisco=linux-arm64 sum=a78aea7970150f46bcd3bb7994c9e6dd90bd7a9ea785920f5a73f6964e3fcda7 ;;
    esac
    mkdir cisco
    # CI fetches it once and caches it; by hand it is fetched here.
    if [ -n "${OPENH264_BZ2:-}" ]; then cp "$OPENH264_BZ2" openh264.bz2; else curl -sSfL --retry 5 --retry-delay 3 -o openh264.bz2 \
      "https://ciscobinary.openh264.org/libopenh264-2.6.0-$cisco.8.so.bz2"; fi
    echo "$sum  openh264.bz2" | sha256sum --strict -c -
    bunzip2 -c openh264.bz2 > cisco/libopenh264.so.8
    echo "Cisco's library needs:"
    readelf -d cisco/libopenh264.so.8 | grep NEEDED
    # Cisco's library asks for glibc 2.34. On an older one the loader stops the whole program as
    # soon as the library is named, so a caller names it only where the glibc is new enough.
    glibc=$(getconf GNU_LIBC_VERSION)
    echo "$glibc"
    if [ "$(printf '2.34\n%s\n' "${glibc#glibc }" | sort -V | head -n 1)" = 2.34 ]; then
      LD_LIBRARY_PATH=$work/cisco make_file h264.mp4 "${h264[@]}"
      made=$("$exe" -hide_banner -i h264.mp4 2>&1 || true)
      grep 'Video: h264' <<<"$made"
    else
      LD_LIBRARY_PATH=$work/cisco fails old.log run "${h264[@]}" h264.mp4
      grep -q "GLIBC_2.34' not found" old.log
      echo "ok: on this glibc Cisco's library is refused by the loader, with no crash"
    fi
    ;;
esac

echo "$name: everything the converter writes was written and read back."
