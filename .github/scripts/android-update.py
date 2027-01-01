#!/usr/bin/env python3
"""An older Sono on the emulator, opened while a newer one is out: the pop-up has to be there on
the first screen. (The phone test builds Sono as version 1.0.0, so the real newest release is
always newer.) Then what a person would do with it: close and reopen Sono, Update now, Later.

usage: android-update.py output-folder   (after android-smoke.sh has installed the app)"""
import os, re, subprocess, sys, time
import xml.etree.ElementTree as ET

PKG = "io.github.fan07.sono"
OUT = sys.argv[1]
POPUP = r"Sono \d+\.\d+\.\d+ is ready"
os.makedirs(OUT, exist_ok=True)
fails = 0


def check(what, ok, more=""):
    global fails
    fails += not ok
    print(f"::{'notice' if ok else 'error'} title=Phone test::{'PASS' if ok else 'FAIL'} {what}{'' if ok else ' ' + str(more)}", flush=True)


def run(*a):
    return subprocess.run(a, capture_output=True, text=True, errors="replace").stdout


def adb(*a):
    return run("adb", "shell", *a)


def shot(name):
    with open(f"{OUT}/{name}.png", "wb") as f:
        subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=f)


def screen():
    """Everything on screen: (text, x, y)."""
    adb("uiautomator", "dump", "/sdcard/ui.xml")
    try:
        root = ET.fromstring(run("adb", "exec-out", "cat", "/sdcard/ui.xml"))
    except ET.ParseError:
        return []
    out = []
    for n in root.iter("node"):
        x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds", "[0,0][0,0]"))[:4])
        if x2 > x1 and y2 > y1:
            out.append(((n.get("text") or n.get("content-desc") or "").strip(), (x1 + x2) // 2, (y1 + y2) // 2))
    return out


def find(pattern, secs):
    end = time.time() + secs
    seen = []
    while time.time() < end:
        seen = screen()
        hits = [n for n in seen if re.fullmatch(pattern, n[0], re.I)]
        if hits:
            return hits[-1]
        time.sleep(1)
    print("on screen:", [n[0] for n in seen if n[0]][:40])
    return None


def tap(pattern, what):
    n = find(pattern, 20)
    if not n:
        shot("stuck")
        check(what, False, "(it isn't on screen)")
        sys.exit(1)
    adb("input", "tap", str(n[1]), str(n[2]))
    time.sleep(2)


def reopen():
    """Closed all the way, then opened again."""
    adb("am", "force-stop", PKG)
    adb("am", "start", "-W", "-n", f"{PKG}/{PKG}.MainActivity")


adb("input", "keyevent", "KEYCODE_WAKEUP")
adb("wm", "dismiss-keyguard")
adb("pm", "grant", PKG, "android.permission.POST_NOTIFICATIONS")

# with Android's animations off Sono keeps still too, whatever its own setting: reading what's on
# screen waits for it to stop moving. (Stays off for the tests after this one)
adb("settings", "put", "global", "animator_duration_scale", "0")

# a new install starts with the welcome screen, once
reopen()
tap("Get started", "a new install shows the welcome screen")
shot("0-profile")
tap("Ghost", "the ready-made pictures are there")
tap("Continue", "a picture can be picked")
shot("0-genres")
tap("Rock", "the genres are there")
tap("Continue", "a genre can be picked")
tap("Start listening", "the welcome screen ends")
check("a new install shows the welcome screen", True)

reopen()
popup = find(POPUP, 60)
shot("1-popup")
check("the welcome screen doesn't come back", not find("Get started", 2))
check("an older Sono shows the update pop-up when it opens", popup)
if not popup:
    print(run("adb", "logcat", "-d", "-t", "300"))
    sys.exit(1)

reopen()
check("it's there again after closing Sono without answering", find(POPUP, 60))

run("adb", "logcat", "-c")
tap("Update now", "Update now")
time.sleep(5)
shot("2-update-now")
opened = [l for l in run("adb", "logcat", "-d", "-b", "all").splitlines() if "START" in l and "act=android.intent.action.VIEW" in l and "dat=https://github.com" in l]
check("Update now opens the download in the browser", opened)

reopen()
check("not updated yet, so it's there the next time too", find(POPUP, 60))
tap("Later", "Later")
shot("3-later")
check("Later closes it", not find(POPUP, 3))

reopen()
time.sleep(25)
shot("4-reopened")
check("and it stays away after Later", not find(POPUP, 3) and find("Library", 10))

adb("am", "force-stop", PKG)
sys.exit(fails > 0)
