#!/usr/bin/env python3
"""Plays the game on a connected device or emulator and saves screenshots.

    python tools/build_apk.py --version 0.1.0 --update-url http://10.0.2.2:8123/latest.json --out build/old.apk
    python tools/build_apk.py --version 0.1.1 --update-url http://10.0.2.2:8123/latest.json --out build/new.apk
    python tools/device_test.py play build/old.apk build/new.apk shots
    python tools/device_test.py towns build/old.apk build/new.apk shots
    python tools/device_test.py update build/old.apk build/new.apk shots
    python tools/device_test.py film build/old.apk build/new.apk shots

"update" offers the new package on a local server and lets the app update
itself. 10.0.2.2 is how an emulator sees its host.
"""

import hashlib
import http.server
import json
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

APP = "io.github.tomiroba.town"
PORT = 8123


def adb(*args, binary=False, check=True):
    r = subprocess.run(["adb", *map(str, args)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120)
    if check and r.returncode:
        sys.exit(f"adb {args}: {r.stdout.decode(errors='replace')}")
    return r.stdout if binary else r.stdout.decode(errors="replace").replace("\r", "").strip()


def shell(cmd, **kw):
    return adb("shell", cmd, **kw)


class Device:
    def __init__(self, out):
        self.out = out
        out.mkdir(parents=True, exist_ok=True)
        self.api = int(shell("getprop ro.build.version.sdk"))
        self.w, self.h = map(int, re.findall(r"(\d+)x(\d+)", shell("wm size"))[-1])
        self.density = int(re.findall(r"(\d+)", shell("wm density"))[-1]) / 160
        print(f"Android API {self.api}, {self.w}x{self.h}, density {self.density}")

    def shot(self, name):
        remote = "/data/local/tmp/shot.png"
        shell(f"screencap -p {remote}")
        adb("pull", remote, self.out / f"{name}.png")

    def tap(self, x, y):
        shell(f"input tap {int(x)} {int(y)}")

    def nodes(self):
        """Texts and positions of everything on screen."""
        # It fails while something moves and must not leave the last screen behind.
        shell("rm -f /data/local/tmp/ui.xml; uiautomator dump /data/local/tmp/ui.xml", check=False)
        xml = shell("cat /data/local/tmp/ui.xml", check=False)
        found = []
        for n in re.findall(r"<node [^>]*>", xml):
            a = dict(re.findall(r'([\w-]+)="([^"]*)"', n))
            b = list(map(int, re.findall(r"-?\d+", a.get("bounds", ""))))
            if len(b) == 4:
                found.append((a.get("text") or a.get("content-desc") or "", (b[0] + b[2]) / 2, (b[1] + b[3]) / 2))
        return found

    def press(self, *labels, tries=6, required=True):
        for _ in range(tries):
            for text, x, y in self.nodes():
                if text.lower() in [l.lower() for l in labels]:
                    self.tap(x, y)
                    time.sleep(1.5)
                    return True
            time.sleep(1)
        if required:
            self.shot("failed")
            self.check()
            sys.exit(f"{labels} not found, on screen: {[n[0] for n in self.nodes() if n[0]]}")
        return False

    def wait_for(self, label, tries=8):
        for _ in range(tries):
            if any(n[0] == label for n in self.nodes()):
                return True
        return False

    def expect(self, label):
        if not self.wait_for(label, 10):
            self.shot("failed")
            self.check()
            sys.exit(f"{label} did not appear")

    def open(self, button, marker):
        """Opens a panel; emulators without a GPU may need a moment."""
        for _ in range(3):
            self.press(button)
            if self.wait_for(marker, 4):
                time.sleep(1)
                return
        self.shot("failed")
        sys.exit(f"{button} did not open")

    def start(self):
        shell(f"am start -W -n {APP}/.MainActivity")

    def version(self):
        return re.search(r"versionName=(\S+)", shell(f"dumpsys package {APP}"))[1]

    def check(self):
        log = adb("logcat", "-d")
        (self.out / "logcat.txt").write_text(log, "utf-8")
        ours = [l for l in log.splitlines() if re.search(r"FATAL EXCEPTION|Fatal signal|E/Town|E Town|AndroidRuntime: ", l)]
        crashed = [l for l in ours if APP in l or "Town" in l or "FATAL" in l]
        if crashed:
            sys.exit("Errors in the log:\n" + "\n".join(ours[:40]))


def serve(apk, version, limited):
    """Stands in for GitHub; limited: too many requests, only the web page answers."""
    data = apk.read_bytes()
    info = {
        "tag_name": f"v{version}",
        "assets": [{
            "name": "town.apk", "size": len(data), "digest": "sha256:" + hashlib.sha256(data).hexdigest(),
            "browser_download_url": f"http://10.0.2.2:{PORT}/town.apk",
        }],
    }

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/releases/latest":
                self.send_response(302)
                self.send_header("Location", f"/releases/tag/v{version}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            if limited and self.path.endswith(".json"):
                self.send_error(403)
                return
            if limited and self.path != f"/releases/download/v{version}/Plopton-{version}.apk":
                self.send_error(404)
                return
            body = json.dumps(info).encode() if self.path.endswith(".json") else data
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            # Slow enough to see the animation.
            step = len(body) if self.path.endswith(".json") else len(body) // 40 + 1
            for i in range(0, len(body), step):
                self.wfile.write(body[i:i + step])
                time.sleep(0 if step == len(body) else 0.2)

        def log_message(self, *a):
            print("server:", a[1])

    s = http.server.ThreadingHTTPServer(("0.0.0.0", PORT), Handler)
    threading.Thread(target=s.serve_forever, daemon=True).start()


def main():
    part, (old, new, out) = sys.argv[1], map(Path, sys.argv[2:5])
    d = Device(out)
    adb("uninstall", APP, check=False)
    adb("install", old)
    # Android explains full screen apps once, on top of the game.
    shell("settings put secure immersive_mode_confirmations confirmed", check=False)
    adb("logcat", "-c")
    {"play": play, "towns": towns, "update": update, "film": film}[part](d, new)
    d.check()
    print("Everything works, version", d.version())


def play(d, _):
    # A burst of screenshots of the opening animation, taken on the device to be quick.
    folder = "/data/local/tmp"
    shell(f"am start -n {APP}/.MainActivity; for i in 0 1 2 3 4 5 6 7 8 9; do screencap -p {folder}/intro$i.png; done")
    for i in range(10):
        adb("pull", f"{folder}/intro{i}.png", d.out / f"0-intro-{i}.png")
    time.sleep(4)
    d.shot("1-start")
    # The tutorial moves on when the player does what it asks for.
    d.press("Island", tries=8)
    d.tap(d.w * .5, d.h * .5)
    d.expect("House")
    d.tap(d.w * .5, d.h * .49)
    d.expect("Take away")
    d.shot("1-tutorial")
    x, y = int(d.w * .5), int(d.h * .47)
    shell(f"input swipe {x} {y} {x} {y} 1500")
    d.expect("Look around")
    # A swipe to the right starts on the colours and still has to turn the town.
    y = int(d.h * .4)
    shell(f"input swipe {d.w * .06:.0f} {y} {d.w * .95:.0f} {y} 700")
    d.expect("Tower")
    d.shot("1-turned")
    shell(f"input swipe {d.w * .95:.0f} {y} {d.w * .06:.0f} {y} 700")
    time.sleep(1)
    d.press("Close")
    for x, y in [(.5, .5), (.5, .5), (.5, .49), (.62, .52), (.62, .52), (.42, .56), (.42, .55), (.55, .58)]:
        d.tap(d.w * x, d.h * y)
        time.sleep(0.4)
    time.sleep(1)
    d.shot("2-built")
    shell(f"input swipe {d.w * .7:.0f} {d.h * .6:.0f} {d.w * .4:.0f} {d.h * .55:.0f} 400")
    time.sleep(1)
    d.press("Undo")
    d.open("How to build", "Start the tutorial")
    d.shot("3-guide")
    d.press("Close")
    d.open("Settings", "Time of day")
    d.shot("3-settings")
    # A slider keeps sideways moves, everywhere else they close the panel.
    x, y = next((x, y) for text, x, y in d.nodes() if text == "Effects")
    y += 38 * d.density
    shell(f"input swipe {d.w * .4:.0f} {y:.0f} {d.w * .9:.0f} {y:.0f} 400")
    d.expect("Time of day")
    for name in ("Dusk", "Sea", "Night"):
        d.press(name)
        d.shot(f"3-theme-{name.lower()}")
    y = next(y for text, _, y in d.nodes() if text == "Time of day")
    for a, b in ((.35, .95), (.9, .3)):
        shell(f"input swipe {d.w * a:.0f} {y:.0f} {d.w * b:.0f} {y:.0f} 300")
        time.sleep(1)
        if any(text == "Time of day" for text, _, _ in d.nodes()):
            d.shot("failed")
            sys.exit("A swipe did not close the settings")
        d.open("Settings", "Time of day")
    d.press("Weather")
    d.press("Rain or snow")
    d.expect("Time of day")
    d.press("Season")
    d.press("Winter")
    d.expect("Time of day")
    shell("input keyevent 4")
    time.sleep(1)
    d.shot("3-night")


def begin(d):
    """Past the opening animation and the tutorial."""
    d.start()
    time.sleep(6)
    d.press("Close", tries=8)


def towns(d, _):
    begin(d)
    d.open("Towns", "New town")
    d.shot("4-towns")
    d.press("Surprise me")
    time.sleep(6)
    d.shot("5-random")
    # The town has to survive the end of the process.
    shell("input keyevent 3")
    time.sleep(2)
    shell(f"am force-stop {APP}")
    d.start()
    time.sleep(6)
    d.shot("6-restored")
    d.open("Towns", "New town")
    d.shot("7-town-list")
    d.press("Close")
    d.press("Photo")
    time.sleep(3)
    pictures = shell("ls -R /sdcard/Pictures /sdcard/DCIM 2>/dev/null", check=False)
    if not re.search(r"\.(png|jpe?g)", pictures):
        d.shot("failed")
        sys.exit(f"The photo is not in the gallery: {pictures}")
    d.press("Remove blocks")
    d.tap(d.w * .5, d.h * .55)
    time.sleep(1)
    d.press("Undo")
    d.shot("8-tools")
    d.open("Settings", "Time of day")
    shell(f"input swipe {d.w * .6:.0f} {d.h * .8:.0f} {d.w * .6:.0f} {d.h * .2:.0f} 500")
    time.sleep(2)
    d.open("Language", "English")
    # Android 5 cannot print other alphabets, so find Russian by its place below English.
    rows = {text: (x, y) for text, x, y in d.nodes()}
    (x, y0), (_, y1) = rows["System language"], rows["English"]
    d.tap(x, 2 * y1 - y0)
    time.sleep(6)
    if any(text in ("Settings", "Undo") for text, _, _ in d.nodes()):
        d.shot("failed")
        sys.exit("The language did not change")
    d.tap(d.w - 36 * d.density, 36 * d.density)
    time.sleep(4)
    d.shot("9-russian")


def film(d, _):
    """Makes the video of the growing town and checks what came out."""
    begin(d)
    d.open("Towns", "New town")
    d.press("Surprise me")
    time.sleep(6)
    d.shot("5-town")
    d.open("Towns", "New town")
    d.press("Film of the town growing")
    time.sleep(3)
    d.shot("5-film")
    # A few minutes without a GPU.
    start = time.time()
    while not any(n[0] == "The film is in your gallery" for n in d.nodes()):
        if time.time() - start > 200 or any(n[0] == "Undo" for n in d.nodes()):
            d.shot("failed")
            d.check()
            sys.exit("The film was not finished")
        time.sleep(2)
    print(f"Film took {time.time() - start:.0f} s")
    d.shot("5-film-done")
    d.check()
    path = shell("ls /sdcard/Movies/Plopton/*.mp4 /sdcard/Movies/*.mp4 2>/dev/null", check=False).splitlines()[0]
    adb("pull", path, d.out / "film.mp4")
    d.press("Close")
    time.sleep(1)
    d.shot("5-film-after")


def update(d, new):
    serve(new, "0.1.1", limited=d.api < 26)
    if d.api >= 26:
        shell(f"appops set {APP} REQUEST_INSTALL_PACKAGES allow")
    else:
        shell("settings put secure install_non_market_apps 1")
        shell("settings put global install_non_market_apps 1", check=False)
    d.start()
    for i in range(4):
        time.sleep(3)
        d.shot(f"8-update-{i}")
    time.sleep(6)
    d.shot("9-install")
    for _ in range(6):
        if d.version() == "0.1.1":
            break
        d.press("Next", "Install", "Update", tries=2, required=False)
        time.sleep(3)
    if d.version() != "0.1.1":
        d.shot("failed")
        d.check()
        sys.exit("The app did not update itself")
    d.start()
    time.sleep(6)
    d.shot("10-updated")


if __name__ == "__main__":
    main()
