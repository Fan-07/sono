#!/usr/bin/env python3
"""Deleting Sono and installing it again: the phone offers to keep Sono's data, and a song that
was downloaded before is still there, and in the library, afterwards.

usage: android-reinstall.py Sono.apk output-folder   (the last test: it deletes the app)"""
import os, re, subprocess, sys, tempfile, time, wave
import xml.etree.ElementTree as ET

PKG = "io.github.fan07.sono"
APK, OUT = sys.argv[1:3]
DATA = f"/data/data/{PKG}"
SONG = f"{DATA}/Music/Sono/Mira Vale/Singles/Kept Song.wav"
os.makedirs(OUT, exist_ok=True)
fails = 0


def check(what, ok, more=""):
    global fails
    fails += not ok
    print(f"::{'notice' if ok else 'error'} title=Phone test::{'PASS' if ok else 'FAIL'} {what}{'' if ok else ' ' + str(more)}", flush=True)


def run(*a):
    r = subprocess.run(a, capture_output=True, text=True, errors="replace")
    return r.stdout + r.stderr


def adb(cmd):
    return run("adb", "shell", cmd)


def shot(name):
    with open(f"{OUT}/{name}.png", "wb") as f:
        subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=f)


def find(pattern, secs):
    """Something on screen by its words: (words, x, y, ticked)."""
    end, seen = time.time() + secs, []
    while time.time() < end:
        adb("uiautomator dump /sdcard/ui.xml")
        try:
            nodes = list(ET.fromstring(run("adb", "exec-out", "cat", "/sdcard/ui.xml")).iter("node"))
        except ET.ParseError:
            nodes = []
        seen = [n.get("text") or n.get("content-desc") or "" for n in nodes]
        for n, words in zip(nodes, seen):
            if re.search(pattern, words, re.I):
                x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds"))[:4])
                return words, (x1 + x2) // 2, (y1 + y2) // 2, n.get("checked") == "true"
        time.sleep(1)
    print("on screen:", [s for s in seen if s][:40])
    return None


def tap(n):
    adb(f"input tap {n[1]} {n[2]}")
    time.sleep(1)


def there(path):
    return "yes" in adb(f"[ -s '{path}' ] && echo yes")


def start():
    adb(f"am start -W -n {PKG}/{PKG}.MainActivity")


run("adb", "root")  # (to look inside Sono's own storage)
run("adb", "wait-for-device")
time.sleep(2)
adb("input keyevent KEYCODE_WAKEUP")
adb("wm dismiss-keyguard")
adb(f"am force-stop {PKG}")

# a song downloaded earlier, and no library that knows about it
wav = os.path.join(tempfile.mkdtemp(), "song.wav")
with wave.open(wav, "wb") as w:
    w.setnchannels(1), w.setsampwidth(2), w.setframerate(22050)
    w.writeframes(b"\x00\x10" * 22050 * 5)
run("adb", "push", wav, "/data/local/tmp/song.wav")
adb(f"mkdir -p '{os.path.dirname(SONG)}' && cp /data/local/tmp/song.wav '{SONG}' && chown -R $(stat -c %u:%g {DATA}) {DATA}/Music && restorecon -R {DATA}/Music && rm -f {DATA}/library.json")
check("a downloaded song to keep (test setup)", there(SONG), adb(f"ls -laR {DATA}/Music"))

# delete Sono the way a person does
# (not as root, which Android's delete box doesn't answer to: it only knows installed apps)
run("adb", "logcat", "-c")
print(adb(f"su 2000 am start -a android.intent.action.DELETE -d package:{PKG}"))
keep = find(r"keep .*data", 30)
shot("1-delete")
check("deleting Sono offers to keep its data", keep)
if not keep:
    print("\n".join([l for l in run("adb", "logcat", "-d").splitlines() if re.search(r"uninstall|packageinstaller", l, re.I)][-30:]))
if keep:
    tap(keep)
    shot("2-keep")
ok = find(r"^(ok|uninstall)$", 10)
if ok:
    tap(ok)
for _ in range(30):
    gone = f"package:{PKG}\n" not in adb("pm list packages").replace("\r", "")
    if gone:
        break
    time.sleep(1)
check("Sono is deleted", gone)
check("the downloaded song is kept", there(SONG))

said = run("adb", "install", APK)
check("Sono installs again", "Success" in said, said)
check("the song is still there", there(SONG))
start()
found = False
for _ in range(45):
    found = "Kept Song" in adb(f"cat {DATA}/library.json")
    if found:
        break
    time.sleep(1)
shot("3-again")
check("and it's back in the library", found, adb(f"ls -la {DATA}"))

adb(f"am force-stop {PKG}")
sys.exit(fails > 0)
