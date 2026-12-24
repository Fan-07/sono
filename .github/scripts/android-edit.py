#!/usr/bin/env python3
"""Sono Offline on the emulator, by tapping what a person would tap: show the phone's music,
select it all, change the artist and album, say no to Android's question, then yes. Afterwards
the files on the phone are read back from outside Sono.

usage: android-edit.py output-folder   (after android-smoke.sh has installed the app)"""
import os, re, subprocess, sys, time
import xml.etree.ElementTree as ET

PKG = "io.github.fan07.sono.offline"
OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
SONGS = ["one.mp3", "two.flac", "three.m4a"]
fails = 0


def check(what, ok, more=""):
    global fails
    fails += not ok
    print(("PASS: " if ok else "FAIL: ") + what + ("" if ok else f" {more}"))
    print(f"::{'notice' if ok else 'error'} title=Phone test::{'PASS' if ok else 'FAIL'} {what}{'' if ok else ' ' + str(more)}", flush=True)


def run(*a):
    return subprocess.run(a, capture_output=True, text=True, errors="replace").stdout


def adb(*a):
    return run("adb", "shell", *a)


def shot(name):
    with open(f"{OUT}/{name}.png", "wb") as f:
        subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=f)


def screen():
    """Everything on screen: (kind, text, x, y)."""
    adb("uiautomator", "dump", "/sdcard/ui.xml")
    try:
        root = ET.fromstring(run("adb", "exec-out", "cat", "/sdcard/ui.xml"))
    except ET.ParseError:
        return []
    out = []
    for n in root.iter("node"):
        x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds", "[0,0][0,0]"))[:4])
        if x2 > x1 and y2 > y1:
            out.append((n.get("class", ""), (n.get("text") or n.get("content-desc") or "").strip(), (x1 + x2) // 2, (y1 + y2) // 2))
    return out


def find(pattern, secs=30, kind=None):
    end = time.time() + secs
    seen = []
    while time.time() < end:
        seen = screen()
        hits = [n for n in seen if re.fullmatch(pattern, n[1], re.I) and (kind is None or n[0].endswith(kind))]
        if hits:
            return hits[-1]
        time.sleep(1)
    print("on screen:", [n[1] for n in seen if n[1]][:40])
    return None


def tap(pattern, what, secs=30):
    n = find(pattern, secs)
    if not n:
        shot("stuck")
        check(what, False, "(it isn't on screen)")
        sys.exit(1)
    adb("input", "tap", str(n[2]), str(n[3]))
    time.sleep(1.5)


def tags(name):
    """(artist, album, title) and a fingerprint of the sound, read from the phone's own file."""
    p = f"{OUT}/back-{name}"
    if os.path.exists(p):
        os.remove(p)
    run("adb", "pull", f"/sdcard/Music/{name}", p)
    said = dict(l.lower().split("=", 1) for l in run("ffprobe", "-v", "error", "-show_entries", "format_tags", "-of", "default=nw=1", p).splitlines() if "=" in l)
    said = {k.removeprefix("tag:"): v for k, v in said.items()}
    return (said.get("artist"), said.get("album"), said.get("title")), run("ffmpeg", "-v", "error", "-i", p, "-map", "0:a", "-c", "copy", "-f", "md5", "-")


# songs another app put on the phone, each with different info
for i, name in enumerate(SONGS):
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"sine=frequency={300 + 100 * i}:duration=8", "-ar", "44100",
                    "-metadata", f"artist=Old Artist {i}", "-metadata", f"album=Old Album {i}", "-metadata", f"title=Song {i}", f"{OUT}/{name}"], check=True)
    run("adb", "push", f"{OUT}/{name}", f"/sdcard/Music/{name}")
adb("content", "call", "--uri", "content://media", "--method", "scan_volume", "--arg", "external_primary")
time.sleep(5)
before = {n: tags(n) for n in SONGS}
print(before)

adb("input", "keyevent", "KEYCODE_WAKEUP")
adb("am", "start", "-W", "-n", f"{PKG}/io.github.fan07.sono.MainActivity")
tap("Show my music", "Show my music is there on the first start", 60)
shot("1-android-asks")
tap("Allow", "Android asks to see the music")
tap("Songs", "the library opens after Allow")
shot("2-library")
check("the phone's own songs are in the library", all(find(f".*Song {i}.*", 20) for i in range(3)))

tap("Select", "Select")
tap("All", "All")
tap("Edit info", "Edit info")
for i, words in enumerate(["Mira%sVale", "Glass%sRooms"]):
    boxes = [n for n in screen() if n[0].endswith("EditText")]
    boxes = [n for n in boxes if "Search" not in n[1]]
    if len(boxes) <= i:
        shot("stuck")
        check("the boxes to fill in", False, boxes)
        sys.exit(1)
    adb("input", "tap", str(boxes[i][2]), str(boxes[i][3]))
    time.sleep(2)
    adb("input", "text", words)
    time.sleep(1)
shot("3-edit")
tap("Save", "Save")
shot("4-android-asks")
tap("Deny|Don.t allow", "Android asks before the files are changed")
time.sleep(2)
check("saying no changes nothing", {n: tags(n) for n in SONGS} == before)

tap("Save", "Save again")
tap("Allow", "Android asks again")
now = {}
for _ in range(20):
    now = {n: tags(n) for n in SONGS}
    if all(now[n][0][:2] == ("mira vale", "glass rooms") for n in SONGS):
        break
    time.sleep(1)
shot("5-after")
print(now)
for i, n in enumerate(SONGS):
    check(f"{n}: the phone's own file has the new artist and album, and kept its title", now[n][0] == ("mira vale", "glass rooms", f"song {i}"), now[n][0])
    check(f"{n}: the music in it is the same", now[n][1] and now[n][1] == before[n][1])
rows = ""
for _ in range(10):
    rows = adb("content", "query", "--uri", "content://media/external/audio/media", "--projection", "_display_name:artist")
    if rows.count("artist=Mira Vale") >= 3:
        break
    time.sleep(1)
check("other apps on the phone see the new artist too", rows.count("artist=Mira Vale") >= 3, rows)
check("nothing left over in Sono", "song-as-it-was" not in adb("run-as", PKG, "find", ".") )
check("no crashes", PKG not in run("adb", "logcat", "-d", "-b", "crash"))
adb("am", "force-stop", PKG)
print(f"{fails} check(s) failed")
sys.exit(fails > 0)
