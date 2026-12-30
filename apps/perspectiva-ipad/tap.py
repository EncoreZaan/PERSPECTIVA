"""Touches the simulated iPad by what is written: tap.py <ipad> <words>…, each a button, `=text` to type.

The words are those the application gives to VoiceOver, which are thereby tried too.
"""
import json
import subprocess
import sys
import time

ipad = sys.argv[1]


def idb(*args):
    return subprocess.run(
        ["idb", *args, "--udid", ipad], check=True, capture_output=True, text=True, timeout=120
    ).stdout


def find(words):
    seen = []
    for _ in range(10):
        seen = json.loads(idb("ui", "describe-all"))
        for e in seen:
            if words in ((e.get("AXLabel") or "").strip(), (e.get("title") or "").strip()):
                return e["frame"]
        time.sleep(1)
    sys.exit(f"{words!r} is not there: {[e.get('AXLabel') for e in seen]}")


for words in sys.argv[2:]:
    if words.startswith("="):
        idb("ui", "text", words[1:])
    else:
        f = find(words)
        at = [str(round(f["x"] + f["width"] / 2)), str(round(f["y"] + f["height"] / 2))]
        print(words, *at)
        idb("ui", "tap", *at)
    time.sleep(3)
