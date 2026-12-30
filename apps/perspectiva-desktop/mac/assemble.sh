#!/bin/sh
# Makes the application for Mac from the programs built for both kinds of processor:
# assemble.sh <folder of what goes with it> <folder to write to>
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$here/../../.."
app="$2/PERSPECTIVA.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for p in perspectiva-desktop perspectiva-mcp; do
  lipo -create -output "$app/Contents/MacOS/$p" \
    "$root/target/aarch64-apple-darwin/release/$p" "$root/target/x86_64-apple-darwin/release/$p"
done
cp "$1"/* "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
icons="$(mktemp -d)/perspectiva.iconset"
mkdir -p "$icons"
for side in 16 32 128 256; do
  sips -z $side $side "$here/../assets/perspectiva.png" --out "$icons/icon_${side}x${side}.png" > /dev/null
  twice=$((side * 2))
  sips -z $twice $twice "$here/../assets/perspectiva.png" --out "$icons/icon_${side}x${side}@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/perspectiva.icns"
# Signed by no one: Macs with Apple processors refuse programs without at least this.
codesign --force --sign - "$app/Contents/MacOS/perspectiva-mcp"
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "$2/PERSPECTIVA-mac.zip"
