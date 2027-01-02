#!/usr/bin/env python3
"""Sono's widgets and its wave on Android's own player, on the emulator: play a song with a
cover, add all three widgets from Settings, use their buttons (with Sono running and not), and look
at the wave in the notification shade and on the lock screen.

usage: android-widgets.py output-folder   (after android-smoke.sh has installed the app)"""
import base64, os, re, subprocess, sys, time
import xml.etree.ElementTree as ET

PKG = "io.github.fan07.sono"
MAIN = f"{PKG}/{PKG}.MainActivity"
OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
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


def show(*names):
    """The screenshots, small and side by side, in the log too: some places can't get at the files."""
    ins = [x for n in names for x in ("-i", f"{OUT}/{n}.png")]
    lay = "".join(f"[{i}]scale=360:-2[s{i}];" for i in range(len(names)))
    lay += "".join(f"[s{i}]" for i in range(len(names))) + (f"hstack={len(names)}" if len(names) > 1 else "null")
    subprocess.run(["ffmpeg", "-v", "error", "-y", *ins, "-filter_complex", lay, "-q:v", "6", "-frames:v", "1", f"{OUT}/sheet.jpg"])
    data = base64.b64encode(open(f"{OUT}/sheet.jpg", "rb").read()).decode()
    print(f"PICTURE {names[0]}")
    for i in range(0, len(data), 3000):
        print("P64:" + data[i:i + 3000])
    print("PICTURE END", flush=True)


def screen():
    adb("uiautomator", "dump", "/sdcard/ui.xml")
    try:
        root = ET.fromstring(run("adb", "exec-out", "cat", "/sdcard/ui.xml"))
    except ET.ParseError:
        return []
    out = []
    for n in root.iter("node"):
        x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds", "[0,0][0,0]"))[:4])
        if x2 > x1 and y2 > y1:
            out.append((n.get("package", ""), (n.get("text") or n.get("content-desc") or "").strip(), (x1 + x2) // 2, (y1 + y2) // 2))
    return out


def sliders(buttons):
    """The slider under each of these buttons: {the button's height: its edges}."""
    out = {}
    root = ET.fromstring(run("adb", "exec-out", "cat", "/sdcard/ui.xml"))  # (as screen() left it)
    for n in root.iter("node"):
        if n.get("class") == "android.widget.ProgressBar":
            box = tuple(map(int, re.findall(r"\d+", n.get("bounds"))))
            above = [b for b in buttons if 0 < box[1] - b[3] < 120]
            if above:
                out[above[-1][3]] = box
    print("sliders:", out)
    for b in buttons:  # (not in the list? it's 88 pixels under the buttons on this screen: the tap will tell)
        out.setdefault(b[3], (70, b[3] + 80, 515, b[3] + 96))
    return out


def find(pattern, secs=20):
    end = time.time() + secs
    seen = []
    while time.time() < end:
        seen = screen()
        hits = [n for n in seen if re.fullmatch(pattern, n[1], re.I)]
        if hits:
            return hits[-1]
        time.sleep(1)
    print("on screen:", [n[1] for n in seen if n[1]][:40])
    return None


def tap(pattern, what, secs=20):
    n = find(pattern, secs)
    if not n:
        shot("stuck")
        show("stuck")
        check(what, False, "(it isn't on screen)")
        sys.exit(1)
    adb("input", "tap", str(n[2]), str(n[3]))
    time.sleep(1.5)


def state():
    """3 = playing, 2 = paused."""
    mine = False
    for l in adb("dumpsys", "media_session").splitlines():
        mine = mine or f"package={PKG}" in l and f"package={PKG}." not in l
        m = mine and re.search(r"\{state=[A-Z_]*\(?(\d+)", l)
        if m:
            return int(m[1])


def wait_state(want, secs=15):
    end = time.time() + secs
    while time.time() < end:
        if state() == want:
            return True
        time.sleep(0.5)
    return False


def moved(a, b, crop):
    """How different two screenshots are in a part of the screen (0 to 255)."""
    px = [subprocess.run(["ffmpeg", "-v", "error", "-i", f"{OUT}/{n}.png", "-vf", f"crop={crop},scale=120:120,format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout for n in (a, b)]
    return sum(abs(x - y) for x, y in zip(*px)) / max(1, len(px[0]))


def tint(name, y):
    """The most colour in a strip of a widget, from its cover to its name (0: only grays)."""
    px = subprocess.run(["ffmpeg", "-v", "error", "-i", f"{OUT}/{name}.png", "-vf", f"crop=200:40:60:{y - 20},scale=40:8:flags=area,format=rgb24", "-f", "rawvideo", "-"], capture_output=True).stdout
    return max(max(px[i:i + 3]) - min(px[i:i + 3]) for i in range(0, len(px), 3))


def shape(name):
    """The wave in the player widget, between its buttons and its slider: how bright each column is, left to right."""
    w = 100
    px = subprocess.run(["ffmpeg", "-v", "error", "-i", f"{OUT}/{name}.png", "-vf", f"crop=400:40:145:172,scale={w}:12,format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout
    return [sum(px[c::w]) for c in range(w)]


def alike(a, b):
    """1: the same shape (also when it's taller or lower). 0 or less: nothing like it."""
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    both = (sum((x - ma) ** 2 for x in a) * sum((y - mb) ** 2 for y in b)) ** 0.5
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / both if both else 1.0


# a song with a colourful cover, and sound at every height that gets louder and quieter, with a beat
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "gradients=s=600x600:c0=0x1b2a6b:c1=0xe0457b:c2=0xffb347:n=3:seed=4:d=1:r=1", "-frames:v", "1", f"{OUT}/cover.png"], check=True)
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*70*t)*(0.2+0.8*exp(-9*mod(t\\,0.5)))+0.2*sin(2*PI*600*t)*(0.6+0.4*sin(2*PI*0.5*t))+0.08*(random(0)-0.5):s=44100:d=600",
                "-i", f"{OUT}/cover.png", "-map", "0", "-map", "1", "-c:v", "copy", "-disposition:v", "attached_pic", "-b:a", "128k",
                "-metadata", "title=Wave Test", "-metadata", "artist=The Emulators", "-metadata", "album=Widgets", f"{OUT}/wave-test.mp3"], check=True)
run("adb", "push", f"{OUT}/wave-test.mp3", "/sdcard/Music/wave-test.mp3")
adb("content", "call", "--uri", "content://media", "--method", "scan_volume", "--arg", "external_primary")
song = None
for _ in range(20):
    m = re.search(r"_id=(\d+)", adb("content", "query", "--uri", "content://media/external/audio/media", "--projection", "_id", "--where", r"_display_name=\'wave-test.mp3\'"))
    if m:
        song = f"content://media/external/audio/media/{m[1]}"
        break
    time.sleep(1)

run("adb", "logcat", "-c")
# the emulator's screen is tiny (320x640): try the shape of a phone people have
W, H = 720, 1520
adb("wm", "size", f"{W}x{H}")
adb("wm", "density", "280")
time.sleep(8)
adb("input", "keyevent", "KEYCODE_WAKEUP")
adb("am", "start", "-W", "-a", "android.intent.action.VIEW", "-d", str(song), "-t", "audio/mpeg", "--grant-read-uri-permission", "-n", MAIN)
check("the song with a cover plays", wait_state(3, 40), state())

# (reading what's on screen waits for it to stop moving, and nothing here does while music
# plays: so pause to look for things)
adb("cmd", "media_session", "dispatch", "pause")
check("it pauses", wait_state(2), state())

# a Sono released while this test runs brings the update pop-up back ("Later" was about the one
# before it), and the next tap would only close it
if any(re.fullmatch("Later", n[1], re.I) for n in screen()):
    tap("Later", "the update pop-up closes")

# 1. the widgets, added from Settings
tap("Settings", "Settings")
# (the pop-up can also show up just after that look for it, and then this tap only closed it)
if any(n[1] == "Pull to fill the screen" for n in screen()):
    if any(re.fullmatch("Later", n[1], re.I) for n in screen()):
        tap("Later", "the update pop-up closes")
    tap("Settings", "Settings, once the pop-up is gone")
for button, name in (("Add player", "player"), ("Add cover", "cover"), ("Add black and white", "mono")):
    for _ in range(14):  # (it's further down the page)
        seen = screen()
        later = [n for n in seen if re.fullmatch("Later", n[1], re.I)]
        if later:  # (the update pop-up, when a release came out a moment ago: it covers the page)
            adb("input", "tap", str(later[-1][2]), str(later[-1][3]))
            time.sleep(1.5)
            continue
        if any(n[1] == button and n[3] < H * 0.7 for n in seen):
            break
        adb("input", "swipe", str(W // 2), str(H * 65 // 100), str(W // 2), str(H * 35 // 100), "400")
        time.sleep(1)
    if name == "player":
        shot("settings")
    tap(button, f"Settings has {button}")
    shot(f"ask-{name}")
    tap("Add to home screen|Add automatically|Add", f"the home screen asks to add the {name}")
adb("input", "keyevent", "KEYCODE_HOME")
time.sleep(3)
show("settings", "ask-player", "ask-cover", "ask-mono")
check("the widget shows the last song", find("Wave Test", 15) is not None)
shot("home-paused")
names = [n[3] for n in screen() if n[1].startswith("Wave Test")]
button = find("Play", 10)
if not button:
    shot("stuck")
    show("home-paused", "stuck")
    check("the widget has a play button", False)
    sys.exit(1)


def press():
    adb("input", "tap", str(button[2]), str(button[3]))


# 2. their buttons, Sono running
press()
check("play on the widget plays", wait_state(3), state())
check("without opening Sono", f"{PKG}/" not in adb("dumpsys window | grep mCurrentFocus"))
time.sleep(14)  # long enough for a wave as loud as the music
for i in range(6):
    shot(f"home-{i}")
    time.sleep(0.8)
show("home-paused", "home-0", "home-2", "home-5")
# how far from gray each player widget is: only the black and white one may have no colour at all
tints = {y: tint("home-0", y) for y in names}
print("colour in the widgets with the song's name, by height:", tints)
check("one widget is black and white, and the others aren't", len(tints) == 3 and sum(t < 4 for t in tints.values()) == 1, tints)
steps = [moved(f"home-{i}", f"home-{i + 1}", "iw:ih*0.85:0:ih*0.08") for i in range(5)]
print("the wave moved by", [round(s, 2) for s in steps])
check("the wave in the widgets moves", sum(steps) > 0.4, steps)
check("and never stands still", min(steps) > 0.03, steps)
# (going up and down in one place, or starting over all the time, keeps the hills where they are)
shapes = [shape(f"home-{i}") for i in range(6)]
least = min(alike(a, b) for i, a in enumerate(shapes) for b in shapes[i + 1:])
print("the shapes were alike by", [round(alike(shapes[0], x), 2) for x in shapes[1:]], "least", round(least, 2))
check("and slides along", least < 0.3, least)
press()
check("pause on the widget pauses", wait_state(2), state())
check("and the widget says so", find("Play", 10) is not None)
press()
check("and plays again", wait_state(3), state())

# swaying while music plays. The emulator runs with animations turned off, and then Sono leaves it out
y = min(names)
name = f"260:36:130:{y - 18}"
still = max(moved(f"home-{i}", f"home-{i + 1}", name) for i in range(5))
adb("settings", "put", "global", "animator_duration_scale", "1")
time.sleep(4)
for i in range(6):
    shot(f"tilt-{i}")
    time.sleep(0.5)
show("tilt-0", "tilt-1", "tilt-2", "tilt-3")
leans = [moved(f"tilt-{i}", f"tilt-{i + 1}", name) for i in range(5)]
print("the song's name moved by", [round(x, 2) for x in leans], "and without tilting", round(still, 2))
check("the widgets sway", max(leans) > still * 1.5 + 1, leans)
# a film of it, in the log too, for people to see whether it's calm; and how much changes from
# one moment to the next: a sway is a bit all the time, a jolt is a lot at once
home = re.search(r"mCurrentFocus=.* ([\w.]+)/", adb("dumpsys", "window"))
home = home[1] if home else "com.google.android.apps.nexuslauncher"
adb("dumpsys", "gfxinfo", home, "reset")
time.sleep(10)
frames = adb("dumpsys", "gfxinfo", home)
print(f"{home} for ten seconds with three widgets:", [l.strip() for l in frames.splitlines() if re.match(r"\s*(Total frames|Janky frames:|\d+th percentile|Number Slow)", l)])
adb("screenrecord", "--time-limit", "12", "--bit-rate", "6000000", "/sdcard/sway.mp4")
run("adb", "pull", "/sdcard/sway.mp4", f"{OUT}/sway.mp4")
subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", f"{OUT}/sway.mp4", "-vf", "crop=560:860:20:40,fps=30", "-c:v", "libx264", "-crf", "27", "-preset", "slow", "-pix_fmt", "yuv420p", "-an", f"{OUT}/sway-small.mp4"])
if os.path.exists(f"{OUT}/sway-small.mp4"):
    data = base64.b64encode(open(f"{OUT}/sway-small.mp4", "rb").read()).decode()
    print("PICTURE sway.mp4")
    for i in range(0, len(data), 3000):
        print("P64:" + data[i:i + 3000])
    print("PICTURE END", flush=True)
    px = subprocess.run(["ffmpeg", "-v", "error", "-i", f"{OUT}/sway.mp4", "-vf", f"fps=5,crop={name},format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout
    size = 260 * 36
    frames = [px[i:i + size] for i in range(0, len(px) - size + 1, size)]
    print("every fifth of a second:", [round(sum(abs(p - q) for p, q in zip(a, b)) / size, 1) for a, b in zip(frames, frames[1:])])
adb("settings", "put", "global", "animator_duration_scale", "0")

# the slider and Previous, on both players (they're the ones with a Previous button; the cover has none)
def position():
    """Where the song is, in seconds, by Android's own count."""
    mine = False
    for l in adb("dumpsys", "media_session").splitlines():
        mine = mine or f"package={PKG}" in l and f"package={PKG}." not in l
        m = mine and re.search(r"\{state=.*?position=(\d+)", l)
        if m:
            return int(m[1]) / 1000
    return -1


def wait_position(low, high, secs=10):
    end = time.time() + secs
    while time.time() < end:
        if low <= position() <= high:
            return True
        time.sleep(0.5)
    return False


press()
check("pause to look at the players", wait_state(2), state())
time.sleep(2)
seen = screen()
prevs = [n for n in seen if n[1] == "Previous"]
check("both players have Previous", len(prevs) == 2, [n[1] for n in seen if n[1]])
bars = sliders(prevs)
for n in prevs:
    x1, y1, x2, y2 = bars[n[3]]
    adb("input", "tap", str(x1 + (x2 - x1) * 3 // 4), str((y1 + y2) // 2))
    began = time.time()
    check("they have a slider, and a tap on it jumps there", wait_position(420, 495), position())
    print("which took", round(time.time() - began, 1), "seconds, asking included")
    check("and it stays paused", state() == 2, state())
    time.sleep(1.5)
    shot(f"slider-{prevs.index(n)}")
    adb("input", "tap", str(n[2]), str(n[3]))
    check("Previous goes back", wait_position(0, 30), position())
    time.sleep(1.5)
show("slider-0", "slider-1")
press()
check("and it plays on", wait_state(3), state())

# 3. Android's own player: notification shade and lock screen
adb("cmd", "statusbar", "expand-notifications")
time.sleep(4)
for i in range(3):
    shot(f"shade-{i}")
    time.sleep(1.3)
show("shade-0", "shade-1", "shade-2")
check("the wave in the notification shade moves", moved("shade-0", "shade-1", "iw:ih*0.5:0:ih*0.1") + moved("shade-1", "shade-2", "iw:ih*0.5:0:ih*0.1") > 0.1)
adb("cmd", "statusbar", "collapse")
adb("input", "keyevent", "KEYCODE_SLEEP")
time.sleep(3)
adb("input", "keyevent", "KEYCODE_WAKEUP")
time.sleep(4)
shot("lock-0")
time.sleep(1.5)
shot("lock-1")
adb("wm", "dismiss-keyguard")
time.sleep(2)

# 4. Sono gone (Android tidied it up): the button still gets the music going
press()
check("pause before Android tidies up", wait_state(2), state())
time.sleep(2)
pid = adb("pidof", PKG).strip()
for _ in range(20): # (Android only lets go of it once it's been in the background for a bit)
    adb("am", "kill", PKG)
    time.sleep(3)
    if adb("pidof", PKG).strip() != pid:
        break
print("killed:", pid, "->", adb("pidof", PKG).strip() or "gone")
if adb("pidof", PKG).strip() == pid:
    print("Android kept Sono around, so this part can't be tried")
else:
    shot("home-gone")
    check("the last song stays on the widget when Sono isn't running", find("Wave Test", 10) is not None)
    press()
    ok = wait_state(3, 40)
    if not ok:
        shot("home-gone-tapped")
    check("play on the widget starts Sono and carries on with the song", ok, state())
shot("end")
show("lock-0", "end")

crash = run("adb", "logcat", "-d", "-b", "crash")
check("no crashes with widgets", PKG not in crash, crash[-1500:])
print("\n".join(l for l in run("adb", "logcat", "-d").splitlines() if re.search(r" Sono *:|sono: |RemoteViews.*sono|exceeds maximum bitmap|AppWidget.*fan07", l))[-4000:])
adb("am", "force-stop", PKG)
adb("wm", "size", "reset")
adb("wm", "density", "reset")
print(f"{fails} check(s) failed")
sys.exit(fails > 0)
