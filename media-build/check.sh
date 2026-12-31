#!/usr/bin/env bash
# Asks the finished program what it can open, and under which licence it is. On Linux and macOS it
# then makes and reads back every format the converter writes, and prints size and start time.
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

# The Windows program's encoders are Windows' own; the converter's tests run it there.
[[ $name != *.exe ]] || exit 0

exe=$(cd "$(dirname "$exe")" && pwd)/$name
work=$(mktemp -d)
cd "$work"
run() { "$exe" -hide_banner -nostdin -loglevel error -y "$@"; }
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
    if run -i source.mp4 -c:v libopenh264 -b:v 1M none.mp4; then echo "the stand-in encoded H.264"; exit 1; fi
    echo "ok: no H.264 without Cisco's library"
    # Cisco's binary, as a user would add it: a folder of its own, named in LD_LIBRARY_PATH.
    # Fetched here for this test only; it is never packed or shipped.
    case $(uname -m) in
      x86_64) cisco=linux64 sum=27ab53323c110b76214c1c72222f459d17febbcd1e252136cadc292b0308d75b ;;
      aarch64) cisco=linux-arm64 sum=a78aea7970150f46bcd3bb7994c9e6dd90bd7a9ea785920f5a73f6964e3fcda7 ;;
    esac
    mkdir cisco
    curl -sSfL --retry 5 --retry-delay 3 -o openh264.bz2 \
      "http://ciscobinary.openh264.org/libopenh264-2.6.0-$cisco.8.so.bz2"
    echo "$sum  openh264.bz2" | sha256sum --strict -c -
    bunzip2 -c openh264.bz2 > cisco/libopenh264.so.8
    echo "Cisco's library needs:"
    readelf -d cisco/libopenh264.so.8 | grep NEEDED
    LD_LIBRARY_PATH=$work/cisco make_file h264.mp4 -i source.mp4 -c:v libopenh264 -b:v 1M -c:a copy
    ;;
esac

echo "$name: everything the converter writes was written and read back."
