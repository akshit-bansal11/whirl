#!/usr/bin/env bash
# Makes Whirl.app, signs it and puts it into a .dmg.
#   scripts/mac/package.sh <stage> <out>
# <stage> holds whirl, whirl-convert, whirl-media, whirl-media-sources.zip and
# THIRD-PARTY-NOTICES.txt. <out> gets Whirl.app, the .dmg, the sources of whirl-media and
# SHA256SUMS. The certificate comes from SIGN_P12 (base64) and SIGN_P12_PASSWORD; neither is put
# on a command line.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
stage=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
: "${SIGN_P12:?}" "${SIGN_P12_PASSWORD:?}"
version=$(cd "$root" && bash scripts/release.sh version)
app=$out/Whirl.app
[ ! -e "$app" ] || { echo "$app exists"; exit 1; }

# The key is opened in a folder and a keychain of its own, both gone at the end.
work=$(mktemp -d)
keychain=$work/sign.keychain-db
before=$(security list-keychains -d user | sed 's/^ *"//; s/"$//')
cleanup() {
  # shellcheck disable=SC2086 # one word for each keychain; their paths have no spaces.
  security list-keychains -d user -s $before
  security delete-keychain "$keychain" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
(
  umask 077
  cd "$work"
  ssl=/usr/bin/openssl
  printf '%s' "$SIGN_P12" | base64 -d > id.p12
  "$ssl" pkcs12 -in id.p12 -passin env:SIGN_P12_PASSWORD -nokeys -clcerts -out cert.pem
  "$ssl" pkcs12 -in id.p12 -passin env:SIGN_P12_PASSWORD -nocerts -nodes | "$ssl" rsa -out key.pem 2>/dev/null
  # Of the temporary keychain only.
  lock=$("$ssl" rand -hex 16)
  security create-keychain -p "$lock" "$keychain"
  security set-keychain-settings "$keychain"
  security unlock-keychain -p "$lock" "$keychain"
  security import key.pem -k "$keychain" -t priv -f openssl -T /usr/bin/codesign
  security import cert.pem -k "$keychain"
  security set-key-partition-list -S apple-tool:,apple: -s -k "$lock" "$keychain" > /dev/null
  "$ssl" x509 -in cert.pem -noout -fingerprint -sha1 | sed 's/.*=//; s/://g' > identity
)
# shellcheck disable=SC2086
security list-keychains -d user -s "$keychain" $before

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for program in whirl whirl-convert whirl-media; do
  cp "$stage/$program" "$app/Contents/MacOS/"
  chmod 755 "$app/Contents/MacOS/$program"
done
cp "$root/LICENSE" "$stage/THIRD-PARTY-NOTICES.txt" "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# The icon of the Windows app: its largest picture, scaled down for the smaller ones.
python3 -I - "$root/src-tauri/icons/icon.ico" "$work/icon.png" <<'PY'
import struct, sys

data = open(sys.argv[1], "rb").read()
entries = [data[6 + 16 * i : 22 + 16 * i] for i in range(struct.unpack_from("<H", data, 4)[0])]
largest = max(entries, key=lambda e: e[0] or 256)
size, offset = struct.unpack_from("<II", largest, 8)
png = data[offset : offset + size]
if not png.startswith(b"\x89PNG"):
    sys.exit("the largest picture of the icon is not a PNG")
open(sys.argv[2], "wb").write(png)
PY
mkdir "$work/Whirl.iconset"
for pair in 16:16x16 32:16x16@2x 32:32x32 64:32x32@2x 128:128x128 256:128x128@2x 256:256x256; do
  sips -z "${pair%:*}" "${pair%:*}" "$work/icon.png" --out "$work/Whirl.iconset/icon_${pair#*:}.png" > /dev/null
done
iconutil -c icns "$work/Whirl.iconset" -o "$app/Contents/Resources/Whirl.icns"

# Inside out, all with the hardened runtime.
sign() {
  codesign --force --timestamp=none --options runtime --keychain "$keychain" \
    --sign "$(cat "$work/identity")" "$@"
}
sign --identifier io.github.akshit-bansal11.whirl.media "$app/Contents/MacOS/whirl-media"
sign --identifier io.github.akshit-bansal11.whirl.convert "$app/Contents/MacOS/whirl-convert"
sign --entitlements "$here/entitlements.plist" "$app"
codesign --verify --deep --strict --verbose=2 "$app"

mkdir "$work/dmg"
ditto "$app" "$work/dmg/Whirl.app"
ln -s /Applications "$work/dmg/Applications"
dmg=Whirl-$version-macos-universal.dmg
hdiutil create -quiet -volname Whirl -srcfolder "$work/dmg" -fs HFS+ -format ULMO "$out/$dmg"
# The source of whirl-media and its libraries, which the LGPL asks for.
sources=Whirl-$version-media-sources-macos.zip
cp "$stage/whirl-media-sources.zip" "$out/$sources"
(cd "$out" && shasum -a 256 "$dmg" "$sources" > SHA256SUMS && shasum -a 256 -c SHA256SUMS)
