#!/bin/sh
# Tries the application on a simulated iPad: try.sh <PERSPECTIVA.app> <folder for pictures> [files]
# With files, only opens each of them, which is for the application that has BIMCraft's engine.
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
if [ $# -gt 2 ]; then
  shift 2
  for file in "$@"; do
    cp "$file" "$data/Documents/Inbox/"
    sleep 25
    look "$(basename "$file")"
    test -z "$(ls "$data/Documents/Inbox")"
  done
  exit
fi
cp "$here/../../fixtures/bimcraft/maison.glb" "$data/Documents/Inbox/"
sleep 10
look given
test -z "$(ls "$data/Documents/Inbox")"
# Left alone, it keeps what was opened; closed and started again, it shows it.
sleep 8
find "$data" -name "last.perspectiva" -o -name "interface.ron" | tee "$pictures/kept.txt"
grep -q last.perspectiva "$pictures/kept.txt"
start again
sleep 12
look again
# By touch. idb is Meta's tool to drive simulated iPads.
if command -v idb > /dev/null; then
  touch() { python3 "$here/touch.py" "$ipad" "$@"; }
  touch 848,153
  look oblique
  # The pencil, then a finger that draws.
  touch 228,159 "150,700>520,900"
  look drawn
  # A text low on the drawing: its box has to stay above the keyboard.
  touch 162,159 300,1150
  look writing
  touch "=Bois clair" enter
  look written
  # With the keys of a keyboard: written in the middle of the word, undone, done again, and Escape puts the
  # tool down. 80: the left arrow, 29: Z, 41: Escape, 22: S.
  touch 520,1150 "=abcd" key:80 key:80 "=X" enter
  look arrows
  touch key:29+command
  look undone
  touch key:29+command+shift key:41
  look again-escaped
  touch key:22+command
  look shortcut
  # Annuler, in the window of the iPad.
  touch 163,400
  look left
  # Projet, Enregistrer…
  touch 203,56 263,289
  sleep 5
  look saving
  # Save, in the window of the iPad.
  touch 866,400
  sleep 3
  look saved
fi
# With a pointer, then lying down.
if command -v xcodegen > /dev/null; then
  start pointer
  sleep 12
  (cd "$here/pointer" && xcodegen generate --quiet)
  # The variables that begin so are given to the trial, without the beginning.
  TEST_RUNNER_PICTURES="$PWD/$pictures" xcodebuild test -project "$here/pointer/Pointer.xcodeproj" \
    -scheme Pointer -destination "id=$ipad" -derivedDataPath "$here/pointer/build" \
    > "$pictures/pointer-trial.txt" 2>&1 || { grep "error:" "$pictures/pointer-trial.txt"; exit 1; }
fi
