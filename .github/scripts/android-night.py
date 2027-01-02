#!/usr/bin/env python3
"""A phone left alone with the screen off: song after song has to play by itself, also once
Android has put the phone into its deepest sleep, where only an app that counts as playing music
may still use the internet. The songs come from a slow server on this machine, so none is here
yet when the one before it ends: the longest gap between two songs there can be.
Then an album of which only the first song can be had: something else has to follow it.

usage: android-night.py output-folder   (after android-smoke.sh has installed the app)"""
import http.server, io, json, math, os, re, struct, subprocess, sys, threading, time, wave

PKG = "io.github.fan07.sono"
DATA = f"/data/data/{PKG}"
OUT = sys.argv[1]
SONGS, SECS, SLOW = 14, 5, 6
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


def song(hz, secs):
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(22050)
        w.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(2 * math.pi * hz * i / 22050))) for i in range(22050 * secs)))
    return out.getvalue()


class Slow(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if "gone" in self.path:
            return self.send_error(404)
        time.sleep(SLOW)
        body = song(300 + 20 * int(re.sub(r"\D", "", self.path) or 0), SECS)
        try:
            self.send_response(200)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except OSError:
            pass  # (the phone hung up)

    def log_message(self, *a):
        pass


def player():
    """What Android's own player says: (state, name of the song). 3 is playing, 2 paused."""
    mine, state = False, None
    for l in adb("dumpsys media_session").splitlines():
        if "package=" in l:
            mine = l.strip() == f"package={PKG}"
        if mine and (m := re.search(r"PlaybackState *\{state=[A-Z_]*\(?(\d+)", l)):
            state = int(m[1])
        if mine and (m := re.search(r"description=(.*?), ", l)):
            return state, m[1]
    return state, None


def in_front():
    """Whether Android counts Sono as playing music, which is what keeps it going."""
    return "isForeground=true" in adb(f"dumpsys activity services {PKG}")


server = http.server.ThreadingHTTPServer(("", 8123), Slow)
threading.Thread(target=server.serve_forever, daemon=True).start()

run("adb", "root")  # (to put a queue into Sono's own storage)
run("adb", "wait-for-device")
time.sleep(2)
with open(f"{OUT}/first.wav", "wb") as f:
    f.write(song(300, 20))
run("adb", "push", f"{OUT}/first.wav", "/data/local/tmp/first.wav")
run("adb", "logcat", "-c")


def item(n, title, secs, page):
    return {"id": f"night:{page}{n}", "path": f"{DATA}/cache/night/{page}{n}.wav", "title": title, "artist": "Zzqx Night Testers", "album": "Night", "album_id": "web:night",
            "duration": float(secs), "url": f"http://10.0.2.2:8123/{page}{n}.wav"}


def leave_alone(items, library=None):
    """Starts Sono with these songs as the queue it left behind (only the first is here), plays
    it, turns the screen off and sends the phone to sleep."""
    adb("dumpsys deviceidle unforce")
    adb("dumpsys battery reset")
    adb("input keyevent KEYCODE_WAKEUP")
    adb("wm dismiss-keyguard")
    adb(f"am force-stop {PKG}")
    with open(f"{OUT}/session.json", "w") as f:
        json.dump({"queue": {"items": items, "order": list(range(len(items))), "at": 0}, "position": 0.0}, f)
    run("adb", "push", f"{OUT}/session.json", "/data/local/tmp/session.json")
    print(adb(f"rm -rf {DATA}/cache/night; mkdir -p {DATA}/cache/night {DATA}/Music && cp /data/local/tmp/first.wav {items[0]['path']} && cp /data/local/tmp/session.json {DATA}/session.json"))
    if library:
        with open(f"{OUT}/library.json", "w") as f:
            json.dump(library, f)
        run("adb", "push", f"{OUT}/library.json", "/data/local/tmp/library.json")
        print(adb(f"cp /data/local/tmp/first.wav {library['tracks'][0]['path']} && cp {DATA}/library.json /data/local/tmp/library.before; cp /data/local/tmp/library.json {DATA}/library.json"))
    adb(f"chown -R $(stat -c %u:%g {DATA}) {DATA}/session.json {DATA}/library.json {DATA}/cache/night {DATA}/Music; restorecon -R {DATA}")
    adb(f"am start -W -n {PKG}/{PKG}.MainActivity")
    for _ in range(40):
        if player()[1]:
            break
        time.sleep(1)
    time.sleep(3)
    adb("cmd media_session dispatch play")
    time.sleep(2)
    check(f"{items[0]['title']} plays", player() == (3, items[0]["title"]), player())
    adb("input keyevent KEYCODE_SLEEP")
    adb("dumpsys battery unplug")
    print("sleep:", adb("dumpsys deviceidle force-idle").strip())


# 1. song after song
leave_alone([item(i, f"Night {i:02}", SECS if i else 20, "") for i in range(SONGS)])
last, seen, lost = f"Night {SONGS - 1:02}", [], None
end = time.time() + 20 + SONGS * (SECS + SLOW + 3)
while time.time() < end and (not seen or seen[-1] != last):
    state, name = player()
    if name and name not in seen:
        seen.append(name)
        print(f"{name}, state {state}, counts as playing: {in_front()}", flush=True)
    if lost is None and not in_front():
        lost = name
        print("Android stopped counting Sono as playing at", name, flush=True)
    time.sleep(1)
time.sleep(SLOW + 2)
check("song after song plays by itself with the screen off", len(seen) == SONGS and player()[0] == 3, (player(), seen))
check("and Android never takes Sono for paused in between", lost is None, f"(at {lost})")

# 2. an album whose other songs can't be had. Nobody knows its artist, so what goes with it is
# the song by them that's on the phone
kept = {"id": "night:kept", "path": f"{DATA}/Music/night-kept.wav", "title": "Kept", "artist": "Zzqx Night Testers", "album": "Other", "album_id": "night:other",
        "track_no": None, "disc": None, "year": None, "duration": 20.0}
leave_alone([item(i, f"Album {i}", 20, "gone") for i in range(5)], {"folders": [], "files": [kept["path"]], "tracks": [kept]})
name, lost = None, False
end = time.time() + 70
while time.time() < end and not (name and not name.startswith("Album")):
    time.sleep(1)
    state, name = player()
    lost = lost or not in_front()
time.sleep(4)
check("when the rest of an album can't play, something else does", player()[0] == 3 and name and not name.startswith("Album"), player())
print("after the album came", name)
check("and Sono counts as playing all the way there", not lost)
check("they were found out while the song before still played", "Album 4 can't be had" in run("adb", "logcat", "-d"))

adb("dumpsys deviceidle unforce")
adb("dumpsys battery reset")
adb("input keyevent KEYCODE_WAKEUP")
adb("wm dismiss-keyguard")
print("\n".join([l for l in run("adb", "logcat", "-d").splitlines() if re.search(r" Sono *:|sono: |Foreground service|ForegroundServiceStart|startForeground|am_freeze|freezing.*fan07", l)][-60:]))
adb(f"am force-stop {PKG}")
adb(f"rm -rf {DATA}/session.json {DATA}/cache/night {DATA}/Music/night-kept.wav {DATA}/library.json; [ -s /data/local/tmp/library.before ] && cp /data/local/tmp/library.before {DATA}/library.json && chown $(stat -c %u:%g {DATA}) {DATA}/library.json && restorecon {DATA}/library.json; rm -f /data/local/tmp/*.json /data/local/tmp/library.before /data/local/tmp/first.wav")
run("adb", "unroot")
run("adb", "wait-for-device")
print(f"{fails} check(s) failed")
sys.exit(fails > 0)
