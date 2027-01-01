#!/usr/bin/env bash
# The real add-ons of Linux and macOS, fetched by Whirl's own downloader: the download tools, Cisco's
# library on Linux, and upscaling by the real engine, on a software Vulkan driver on Linux and on
# whatever graphics the machine has on a Mac. For GitHub Actions only:
# it downloads and runs outside programs. No video site is contacted.
set -euo pipefail
test -n "${GITHUB_ACTIONS:-}" || { echo 'for GitHub Actions only'; exit 1; }

exe=$(realpath "$1")
work=$(mktemp -d "$RUNNER_TEMP/upscale.XXXX")
mac=
tools='video openh264'
if [ "$(uname -s)" = Darwin ]; then
    mac=1
    tools=video
    export HOME="$work/home"
    addons="$HOME/Library/Application Support/Whirl/addons"
    # As in the package: the hardened runtime, which the programs it starts must get along with.
    codesign --force --options runtime --sign - "$exe"
else
    export XDG_DATA_HOME="$work/data"
    addons="$XDG_DATA_HOME/whirl/addons"
fi

get() { printf '{}\n' | "$exe" addon-get --id "$1" --dir "$addons"; }
run() { printf '{}\n' | "$exe" run --to upscale --option "$1" --out "$2" -- "$work/small.png"; }

# The signature every program needs on Apple silicon, and no mark that would have macOS refuse it.
signed() {
    [ -n "$mac" ] || return 0
    if [ "$(uname -m)" = arm64 ]; then
        codesign --verify --architecture arm64 --verbose=2 "$1"
        codesign -dv --architecture arm64 "$1" 2>&1 | grep flags=
    fi
    ! xattr "$1" | grep -q com.apple.quarantine
}

for id in $tools; do
    get "$id" | tail -n 1
    test "$("$exe" addon-check --id "$id" --dir "$addons")" = ok
done
signed "$addons/yt-dlp"
signed "$addons/qjs"
"$addons/yt-dlp" --version
"$addons/qjs" -e 'console.log("qjs runs")'

if [ "$(uname -m)" = aarch64 ]; then
    # No engine for this processor: said, and nothing fetched.
    if get upscaling > "$work/said" 2>&1; then exit 1; fi
    grep 'no program for this processor' "$work/said"
    exit 0
fi

for id in upscale-fast upscale-photo upscale-hifi; do
    get "$id" | tail -n 1
done
ls -l "$addons"

python3 -I - "$work/small.png" <<'PY'
import struct, sys, zlib
def chunk(name, data):
    return struct.pack('>I', len(data)) + name + data + struct.pack('>I', zlib.crc32(name + data))
rows = b''.join(b'\0' + bytes((x * 4, y * 4, 128)[i] for x in range(64) for i in range(3)) for y in range(64))
open(sys.argv[1], 'wb').write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 64, 64, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))
PY

if [ -n "$mac" ]; then
    signed "$addons/realesrgan-ncnn-vulkan"
    # Not every machine has a graphics card the engine can use.
    out=$(mktemp -d "$work/out.XXXX")
    if ! run 2x:fast "$out" > "$work/said" 2>&1; then
        cat "$work/said"
        # What the engine itself says, to be read in the log.
        direct() {
            "$addons/realesrgan-ncnn-vulkan" -v -i "$work/small.png" -o "$work/direct.png" \
                -n RealESRGAN_General_x4_v3 -s 4 -m "$addons/models/.." -f png || echo "engine status $?"
        }
        direct
        mkdir "$addons/models"
        echo 'with a models folder there:'
        direct
        grep 'Needs a graphics card with Vulkan.' "$work/said"
        test -z "$(ls -A "$out")"
        echo 'DECLARED ONLY: no usable graphics card here, so no picture was upscaled.'
        exit 0
    fi
    rm -r "$out"
else
    mkdir "$work/none"
    if VK_DRIVER_FILES=/nonexistent VK_ICD_FILENAMES=/nonexistent run 4x:fast "$work/none" > "$work/said" 2>&1; then
        echo 'a run without a driver must fail'
        exit 1
    fi
    grep 'Needs a graphics card with Vulkan.' "$work/said"
    test -z "$(ls -A "$work/none")"
fi

for option in 2x:fast 4x:photo 4x:drawings 4x:fidelity 16x:fast; do
    out=$(mktemp -d "$work/out.XXXX")
    run "$option" "$out"
    python3 -I -c '
import struct, sys, pathlib
[file] = pathlib.Path(sys.argv[1]).iterdir()
side = struct.unpack(">II", file.read_bytes()[16:24])
want = 64 * int(sys.argv[2].split("x")[0])
assert side == (want, want), side
print(file.name, side)
' "$out" "$option"
done
