#!/usr/bin/env bash
# Test media made with FFmpeg: a plain MP4, an HTML page, HLS and DASH with several heights, a
# separate sound track and subtitles, live and broken cases.
set -euo pipefail
out=$1
mkdir -p "$out"
cd "$out"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }
video=(-f lavfi -i testsrc2=size=1280x720:rate=25:duration=12)
sound=(-f lavfi -i sine=frequency=440:sample_rate=48000:duration=12)
x264=(-c:v libx264 -preset veryfast -pix_fmt yuv420p -g 50 -keyint_min 50 -sc_threshold 0)

ff "${video[@]}" "${sound[@]}" "${x264[@]}" -b:v 1500k -c:a aac -b:a 128k -movflags +faststart direct.mp4
ff "${video[@]}" "${sound[@]}" "${x264[@]}" -b:v 6M -c:a aac -b:a 192k big.mp4

cat > page.html <<'HTML'
<!doctype html><html lang="en"><head><title>Page: with a video / test?</title></head>
<body><video controls><source src="direct.mp4" type="video/mp4"></video></body></html>
HTML
echo '<!doctype html><title>no media</title><p>Nothing here.</p>' > plain.html

printf 'WEBVTT\n\n00:00:01.000 --> 00:00:04.000\nHello\n\n00:00:05.000 --> 00:00:08.000\n<i>World</i>\n' > en.vtt
sed 's/Hello/Hallo/;s/World/Welt/' en.vtt > de.vtt

for kind in ts fmp4; do
  mkdir -p hls-$kind
  if [ $kind = ts ]; then seg=(-hls_segment_type mpegts); ext=ts; else seg=(-hls_segment_type fmp4); ext=m4s; fi
  for h in 240 360 720; do
    ff "${video[@]}" "${x264[@]}" -vf scale=-2:$h -b:v $((h*2))k -an -f hls -hls_time 2 -hls_playlist_type vod "${seg[@]}" \
      -hls_fmp4_init_filename init$h.mp4 -hls_segment_filename hls-$kind/v$h-%d.$ext hls-$kind/v$h.m3u8
  done
  ff "${sound[@]}" -c:a aac -b:a 128k -f hls -hls_time 2 -hls_playlist_type vod "${seg[@]}" \
    -hls_fmp4_init_filename inita.mp4 -hls_segment_filename hls-$kind/a-%d.$ext hls-$kind/a.m3u8
  for l in en de; do
    cp $l.vtt hls-$kind/$l.vtt
    printf '#EXTM3U\n#EXT-X-TARGETDURATION:12\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:12,\n%s.vtt\n#EXT-X-ENDLIST\n' $l > hls-$kind/$l.m3u8
  done
  {
    echo '#EXTM3U'
    echo '#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="English",LANGUAGE="en",DEFAULT=YES,URI="a.m3u8"'
    echo '#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",NAME="English",LANGUAGE="en",URI="en.m3u8"'
    echo '#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",NAME="German",LANGUAGE="de",URI="de.m3u8"'
    for spec in 240:426x240:600000 360:640x360:900000 720:1280x720:1700000; do
      IFS=: read -r h res rate <<<"$spec"
      echo "#EXT-X-STREAM-INF:BANDWIDTH=$rate,RESOLUTION=$res,FRAME-RATE=25,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"a\",SUBTITLES=\"s\""
      echo "v$h.m3u8"
    done
  } > hls-$kind/master.m3u8
done

# Picture and sound in one stream, as many sites serve it.
mkdir -p muxed
ff "${video[@]}" "${sound[@]}" "${x264[@]}" -b:v 1M -c:a aac -f hls -hls_time 2 -hls_playlist_type vod muxed/index.m3u8

dash() { # folder, segment type, codec arguments...
  local folder=$1 type=$2; shift 2
  mkdir -p "$folder"
  ff "${video[@]}" "${sound[@]}" -map 0:v -map 0:v -map 0:v -map 1:a "$@" -s:v:0 426x240 -s:v:1 640x360 -s:v:2 1280x720 \
    -b:v:0 400k -b:v:1 800k -b:v:2 1600k -metadata:s:a:0 language=eng -f dash -seg_duration 2 -dash_segment_type $type \
    -adaptation_sets 'id=0,streams=v id=1,streams=a' "$folder/index.mpd"
  cp en.vtt de.vtt "$folder/"
  python3 -I - "$folder/index.mpd" <<'PY'
import sys
path = sys.argv[1]
subs = ''.join(f'<AdaptationSet mimeType="text/vtt" lang="{l}"><Representation id="sub-{l}" bandwidth="256"><BaseURL>{l}.vtt</BaseURL></Representation></AdaptationSet>' for l in ('en', 'de'))
text = open(path).read().replace('</Period>', subs + '</Period>')
open(path, 'w').write(text)
PY
}
dash dash-h264 mp4 "${x264[@]}" -c:a aac -b:a 128k
dash dash-vp9 webm -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -g 50 -c:a libopus -b:a 96k

# Live: a playlist without an end, and a manifest that says dynamic.
grep -v ENDLIST muxed/index.m3u8 | grep -v PLAYLIST-TYPE > muxed/live.m3u8
sed 's/type="static"/type="dynamic" minimumUpdatePeriod="PT2S" availabilityStartTime="2020-01-01T00:00:00Z"/' dash-h264/index.mpd > dash-h264/live.mpd
ls -R . | head -80

# A title outside the Windows code page, and AV1 picture with Opus sound.
printf '<!doctype html><meta charset="utf-8"><title>Caf\xc3\xa9 \xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e \xc5\x9f</title><video><source src="direct.mp4" type="video/mp4"></video>\n' > unicode.html
ff "${video[@]}" -c:v libsvtav1 -preset 10 -an av1.mp4
ff "${sound[@]}" -c:a libopus opus.webm
