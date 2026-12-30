#!/bin/sh
# Gives the pointer of this Mac to the simulated iPad, as a trackpad would: pointer.sh <ipad> <folder for
# pictures>. The window of the simulator must be open. Places are parts of that window.
set -eu
ipad="$1"
pictures="$2"
look() { xcrun simctl io "$ipad" screenshot "$pictures/$1.png"; }
menu() {
  osascript -e 'tell application "Simulator" to activate' -e 'delay 1' -e "tell application \"System Events\" to tell process \"Simulator\" to $1"
}
menu 'get name of every menu item of menu 1 of menu bar item "I/O" of menu bar 1'
menu 'get name of every menu item of menu 1 of menu item "Input" of menu 1 of menu bar item "I/O" of menu bar 1'
menu 'click menu item "Send Pointer to Device" of menu 1 of menu item "Input" of menu 1 of menu bar item "I/O" of menu bar 1'
window="$(menu 'get {position, size} of window 1' | tr -d ' ')"
echo "window $window"
cat > "$pictures/pointer.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let n = CommandLine.arguments[1].split(separator: ",").compactMap { Double($0) }
let at = { (x: Double, y: Double) in CGPoint(x: n[0] + n[2] * x, y: n[1] + n[3] * y) }
let kind = CommandLine.arguments[2]
let (x, y) = (Double(CommandLine.arguments[3])!, Double(CommandLine.arguments[4])!)
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(30000) }
func mouse(_ t: CGEventType, _ p: CGPoint) { post(CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: .left)) }
for i in 1...15 { mouse(.mouseMoved, at(x + Double(15 - i) * 0.005, y)) }
if kind == "click" { mouse(.leftMouseDown, at(x, y)); mouse(.leftMouseUp, at(x, y)) }
if kind == "scroll" {
  for i in 0..<12 {
    let e = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: -20, wheel2: -8, wheel3: 0)
    e?.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
    e?.setIntegerValueField(.scrollWheelEventScrollPhase, value: i == 0 ? 1 : (i == 11 ? 4 : 2))
    post(e)
  }
}
SWIFT
swiftc -o pointer "$pictures/pointer.swift"
look pointer-before
./pointer "$window" move 0.62 0.13
sleep 2
look pointer-hover
./pointer "$window" scroll 0.35 0.55
sleep 3
look pointer-paper
./pointer "$window" scroll 0.85 0.6
sleep 3
look pointer-panel
./pointer "$window" click 0.62 0.13
sleep 2
look pointer-click
screencapture -x "$pictures/pointer-mac.png" || true
