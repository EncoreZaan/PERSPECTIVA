"""Touches the simulated iPad: touch.py <ipad> <gesture>…

A gesture is `x,y` for a tap, `x,y>x,y` for a finger that slides, `=words` to write, `enter`. Places are in
points: the interface is laid out the same in `crates/perspectiva-ui/tests`, 32 points higher. The
simulator does not say what is written on the buttons, though the application tells it.
"""
import subprocess
import sys
import time

ipad = sys.argv[1]


def idb(*args):
    subprocess.run(["idb", "ui", *args, "--udid", ipad], check=True, timeout=120)


for gesture in sys.argv[2:]:
    print(gesture, flush=True)
    if gesture.startswith("="):
        idb("text", gesture[1:])
    elif gesture == "enter":
        idb("key", "40")
    elif ">" in gesture:
        start, end = gesture.split(">")
        idb("swipe", *start.split(","), *end.split(","), "--duration", "0.6")
    else:
        idb("tap", *gesture.split(","))
    time.sleep(3)
