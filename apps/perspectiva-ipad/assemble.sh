#!/bin/sh
# Makes the application from the program built for one kind of iPad, a real one or a simulated one:
# assemble.sh <aarch64-apple-ios|aarch64-apple-ios-sim> <folder to write to> [files that go with it]
# For a real one, also PERSPECTIVA-iPad.ipa. Nobody has signed it: who installs it does, with their own
# Apple account. See docs/IPAD.md.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
target="$1"
out="$2"
shift 2
case "$target" in
  aarch64-apple-ios) platform=iPhoneOS ;;
  aarch64-apple-ios-sim) platform=iPhoneSimulator ;;
  *) echo "unknown target: $target" >&2; exit 1 ;;
esac
app="$out/Payload/PERSPECTIVA.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)"
mkdir -p "$app"
cp "$here/target/$target/release/perspectiva-ipad" "$app/"
[ $# -eq 0 ] || cp "$@" "$app/"
sed -e "s/@VERSION@/$version/" -e "s/@PLATFORM@/$platform/" "$here/Info.plist" > "$app/Info.plist"
plutil -lint "$app/Info.plist"
icon="$here/../perspectiva-web/assets/icon-512.png"
sips -z 76 76 "$icon" --out "$app/icon76x76~ipad.png" > /dev/null
sips -z 152 152 "$icon" --out "$app/icon76x76@2x~ipad.png" > /dev/null
sips -z 167 167 "$icon" --out "$app/icon83.5x83.5@2x~ipad.png" > /dev/null
codesign --force --sign - "$app"
[ "$platform" = iPhoneSimulator ] || (cd "$out" && zip -qry PERSPECTIVA-iPad.ipa Payload)
