#!/bin/sh
# Tries the application on a simulated iPad: try.sh <PERSPECTIVA.app> <folder for pictures>
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
app="$1"
pictures="$2"
id=io.github.encorezaan.perspectiva
mkdir -p "$pictures"
kind="$(xcrun simctl list devicetypes | sed -n 's/.*(\(com.apple.CoreSimulator.SimDeviceType.iPad-Pro-13-inch-[^)]*\)).*/\1/p' | tail -1)"
echo "$kind"
ipad="$(xcrun simctl create PERSPECTIVA "$kind")"
xcrun simctl boot "$ipad"
xcrun simctl bootstatus "$ipad" -b > /dev/null
xcrun simctl install "$ipad" "$app"
look() { xcrun simctl io "$ipad" screenshot "$pictures/$1.png"; }
start() { xcrun simctl launch --stdout="$PWD/$pictures/$1.txt" --stderr="$PWD/$pictures/$1-errors.txt" --terminate-running-process "$ipad" "$id"; }
# What went wrong, if it closes: its own words, what the system noted, and where it stopped.
tell() {
  xcrun simctl spawn "$ipad" log show --style compact --last 5m --predicate 'process == "perspectiva-ipad"' > "$pictures/log.txt" 2>&1 || true
  cp "$HOME"/Library/Logs/DiagnosticReports/perspectiva-ipad* "$pictures/" 2>/dev/null || true
}
trap tell EXIT
start first
sleep 15
look first
# As "Copy to PERSPECTIVA" does from another application.
data="$(xcrun simctl get_app_container "$ipad" "$id" data)"
mkdir -p "$data/Documents/Inbox"
cp "$here/../../fixtures/bimcraft/maison.glb" "$data/Documents/Inbox/"
sleep 10
look given
test -z "$(ls "$data/Documents/Inbox")"
# Closed and started again, it shows the same project.
xcrun simctl ui "$ipad" appearance dark || true
sleep 35
start again
sleep 12
look again
find "$data" -name "last.perspectiva" -o -name "interface.ron" | tee "$pictures/kept.txt"
grep -q last.perspectiva "$pictures/kept.txt"
