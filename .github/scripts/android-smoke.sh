#!/usr/bin/env bash
# Tries the phone app on an Android emulator the way a person would:
#   open Sono, open a song with it from another app, lock the screen, press the
#   headphone/lock-screen buttons, and check the music does what it should each time.
# Each check prints PASS or FAIL (and a note on the GitHub run); any FAIL fails the job.
#
# usage: android-smoke.sh path/to/Sono.apk
#   PKG=io.github.fan07.sono.offline tries Sono Offline instead, and that it can't go online
set -u
APK="$1"
PKG=${PKG:-io.github.fan07.sono}
MAIN="$PKG/io.github.fan07.sono.MainActivity" # (the class keeps its name in every version of the app)
OUT=${OUT:-out/phone-test}
mkdir -p "$OUT"
fails=0

pass() { echo "PASS: $1"; echo "::notice title=Phone test::PASS $1"; }
fail() { echo "FAIL: $1"; echo "::error title=Phone test::FAIL $1"; fails=$((fails + 1)); }
shot() { adb exec-out screencap -p > "$OUT/$1.png" 2>/dev/null || true; }

# The media session's state, as Android itself sees it: 3 = playing, 2 = paused.
# (newer Androids write it as "state=PLAYING(3)", older ones as "state=3")
state() {
  adb shell dumpsys media_session | awk -v pkg="$PKG" '
    $0 ~ "package=" pkg { mine = 1 }
    mine && /PlaybackState *\{/ {
      if (match($0, /\{state=[A-Z_]*\(?[0-9]+/)) { s = substr($0, RSTART, RLENGTH); gsub(/[^0-9]/, "", s); print s; exit }
    }'
}
# Waits up to $2 seconds for the state to become $1.
wait_state() {
  for _ in $(seq 1 "$2"); do
    [ "$(state)" = "$1" ] && return 0
    sleep 1
  done
  return 1
}
# Whether Sono holds on to Google Play services' fonts right now: when Play services restarts
# (to update itself), Android stops whoever does, music and all.
holds_fonts() {
  adb shell dumpsys activity providers | tr -d '\r' | awk -v pkg=":$PKG/" '
    /ContentProviderRecord\{/ { mine = /FontsProvider/ }
    mine && /->/ && index($0, pkg) && !/ s0\// { print; found = 1 }
    END { exit !found }'
}
alive() { [ -n "$(adb shell pidof "$PKG" | tr -d '\r')" ]; }

adb logcat -c
adb install -r "$APK" || { fail "the app installs"; exit 1; }
pass "the app installs ($(du -h "$APK" | cut -f1))"

# Sono Offline: Android itself won't let it online, and it sits next to normal Sono
if [ "$PKG" = io.github.fan07.sono.offline ]; then
  if adb shell dumpsys package "$PKG" | grep -q "android.permission.INTERNET"; then fail "no permission to use the internet"; else pass "no permission to use the internet"; fi
  if adb shell pm list packages | tr -d '\r' | grep -qx "package:io.github.fan07.sono"; then pass "normal Sono is still installed next to it"; else fail "normal Sono is still installed next to it"; fi
fi

# 1. it opens and stays open
adb shell am start -W -n "$MAIN" > /dev/null
sleep 20
shot 1-opened
if alive && ! adb logcat -d -b crash | grep -q "$PKG"; then pass "Sono opens without crashing"; else fail "Sono opens without crashing"; fi

# (Sono cleans up 6, 15, 30 and 60 seconds after it opened: a slow emulator can need a later one)
for _ in $(seq 1 10); do holds_fonts > /dev/null || break; sleep 5; done
if held=$(holds_fonts); then fail "doesn't depend on Play services staying up ($held)"; else pass "doesn't depend on Play services staying up"; fi

# 2. "Open with Sono" from another app: a song the phone's media library knows about
python3 - "$OUT/sono-test.wav" <<'EOF'
import math, struct, sys, wave
rate, secs = 22050, 300
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate)
    frames = bytearray()
    for i in range(rate * secs):
        t = i / rate
        f = 220 * (1 + (int(t) % 4) / 4)  # a little tune, so it isn't one flat beep
        v = int(9000 * math.sin(2 * math.pi * f * t))
        frames += struct.pack("<h", v)
    w.writeframes(bytes(frames))
EOF
adb push "$OUT/sono-test.wav" /sdcard/Music/sono-test.wav > /dev/null
adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Music/sono-test.wav > /dev/null 2>&1 || true
adb shell content call --uri content://media --method scan_volume --arg external_primary > /dev/null 2>&1 || true
id=""
for _ in $(seq 1 20); do
  id=$(adb shell content query --uri content://media/external/audio/media --projection _id --where "_display_name=\'sono-test.wav\'" 2>/dev/null | sed -n 's/.*_id=\([0-9]*\).*/\1/p' | head -n1)
  [ -n "$id" ] && break
  sleep 1
done
if [ -z "$id" ]; then
  fail "the test song shows up in the phone's media library (test setup)"
else
  uri="content://media/external/audio/media/$id"
  echo "test song: $uri"
  adb shell am start -W -a android.intent.action.VIEW -d "$uri" -t audio/x-wav --grant-read-uri-permission -n "$MAIN" > /dev/null
  if wait_state 3 30; then pass "a song opened with Sono from another app plays"; else fail "a song opened with Sono from another app plays (state: $(state))"; fi
  sleep 3
  shot 2-playing

  # 3. the "now playing" notification, and the service that keeps the music going
  if adb shell dumpsys notification --noredact | grep -q "pkg=$PKG"; then pass "the now-playing notification shows"; else fail "the now-playing notification shows"; fi
  if adb shell dumpsys activity services "$PKG" | grep -q "isForeground=true"; then pass "the background-playback service is running"; else fail "the background-playback service is running"; fi

  # 4. lock the screen: the music keeps going
  adb shell input keyevent KEYCODE_SLEEP
  sleep 25
  if alive && [ "$(state)" = 3 ]; then pass "keeps playing with the screen off"; else fail "keeps playing with the screen off (state: $(state))"; fi

  # 5. the lock screen's and notification's buttons (they talk to Sono's media session), screen still off
  adb shell cmd media_session dispatch pause
  if wait_state 2 10; then pass "pause from the lock screen"; else fail "pause from the lock screen (state: $(state))"; fi
  adb shell cmd media_session dispatch play
  if wait_state 3 10; then pass "play from the lock screen"; else fail "play from the lock screen (state: $(state))"; fi

  # 6. the button on wired or Bluetooth headphones (one button: play/pause)
  # with the screen off, the emulator drops typed-in key presses before any app could see
  # them, so there it's handed over the way Android hands over a real headset's press
  adb shell cmd media_session dispatch play-pause
  if wait_state 2 10; then pass "headphone button pauses (screen off)"; else fail "headphone button pauses (screen off) (state: $(state))"; fi
  adb shell cmd media_session dispatch play-pause
  if wait_state 3 10; then pass "headphone button plays again (screen off)"; else fail "headphone button plays again (screen off) (state: $(state))"; fi
  # with the screen on, as a real key press, all the way through Android's key handling
  adb shell input keyevent KEYCODE_WAKEUP
  sleep 2
  adb shell input keyevent KEYCODE_MEDIA_PLAY_PAUSE
  if wait_state 2 10; then pass "headphone button pauses (screen on)"; else fail "headphone button pauses (screen on) (state: $(state))"; fi
  adb shell input keyevent KEYCODE_MEDIA_PLAY_PAUSE
  if wait_state 3 10; then pass "headphone button plays again (screen on)"; else fail "headphone button plays again (screen on) (state: $(state))"; fi

  # 7. unlocked: still there, still playing
  adb shell input keyevent KEYCODE_WAKEUP
  adb shell wm dismiss-keyguard > /dev/null 2>&1 || true
  sleep 3
  shot 3-back
  if alive && [ "$(state)" = 3 ]; then pass "still playing after unlocking"; else fail "still playing after unlocking (state: $(state))"; fi

  # 8. a phone call: the music makes way, and comes back after
  adb emu gsm call 5551234 > /dev/null
  if wait_state 2 15; then pass "makes way for a phone call"; else fail "makes way for a phone call (state: $(state))"; fi
  sleep 3
  adb emu gsm cancel 5551234 > /dev/null
  if wait_state 3 20; then pass "comes back after the call"; else fail "comes back after the call (state: $(state))"; fi

  # another song picked while one plays: what the phone had queued up of the old one is
  # dropped (by closing the sound output and opening it again), and the new one really plays
  adb shell am start -W -a android.intent.action.VIEW -d "$uri" -t audio/x-wav --grant-read-uri-permission -n "$MAIN" > /dev/null
  sleep 8
  dropped=$(adb logcat -d | grep -o "another song was picked, dropping.*" | tail -n 1)
  at() { adb shell dumpsys media_session | awk -v pkg="$PKG" '$0 ~ "package=" pkg { mine = 1 } mine && match($0, /, position=[0-9]+/) { print substr($0, RSTART + 11, RLENGTH - 11); exit }'; }
  first=$(at); sleep 7; second=$(at)
  if [ -n "$dropped" ] && [ "$(state)" = 3 ] && [ "${second:-0}" -gt "${first:-0}" ]; then
    pass "a picked song plays, and the old one stops at once ($dropped, then ${first} to ${second} ms)"
  else
    fail "a picked song plays, and the old one stops at once (log: '${dropped}', state: $(state), ${first:-?} to ${second:-?} ms)"
  fi

  # 9. another app plays something: Sono makes way, and comes back if that was only short.
  # (the other app is normal Sono, which is installed next to Sono Offline by then)
  if [ "$PKG" = io.github.fan07.sono.offline ]; then
    adb shell am start -W -a android.intent.action.VIEW -d "$uri" -t audio/x-wav --grant-read-uri-permission -n io.github.fan07.sono/io.github.fan07.sono.MainActivity > /dev/null
    if wait_state 2 30; then pass "makes way for another app's sound"; else fail "makes way for another app's sound (state: $(state))"; fi
    sleep 4
    adb shell am force-stop io.github.fan07.sono
    if wait_state 3 20; then pass "comes back after a short clip"; else fail "comes back after a short clip (state: $(state))"; fi
  fi
fi

if adb logcat -d -b crash | grep -q "$PKG"; then fail "no crashes the whole time"; else pass "no crashes the whole time"; fi

# for looking into a failure: what Sono and Android said
echo "== what Android did with Sono's process =="
adb logcat -d -b events | grep -iE "fan07" | grep -E "am_proc|am_kill|am_anr|am_crash|am_freeze|am_unfreeze|am_low|am_stop|am_finish|am_pause|am_destroy|am_foreground" | tail -n 40 || true
adb logcat -d | grep -iE "fan07" | grep -iE "ActivityManager|ActivityTaskManager|libprocessgroup|lowmemorykiller|Freezer|has died|Killing|ForegroundService" | tail -n 40 || true
echo "== fonts, emoji and Play services restarting =="
adb logcat -d | grep -iE "FontsProvider|FontsContract|FontProvider|EmojiCompat|FontLookup|font.*(request|fetch|download)|com.google.android.gms.persistent.*(kill|died|proc)|(Killing|Force stopping).*gms" | cut -c1-260 | tail -n 50 || true
echo "== who gets the media buttons =="
adb logcat -d | grep -E "Media button session|MediaSessionService|MediaSessionStack|PhoneWindowManager.*(MEDIA|media)" | tail -n 30 || true
echo "== Sono's own lines =="
adb logcat -d | grep -E " Sono *:|sono: |MediaFocusControl" | tail -n 60 || true
adb logcat -d > "$OUT/logcat.txt"
adb shell dumpsys media_session > "$OUT/media_session.txt"
grep -iE "sono|RustStdoutStderr|AndroidRuntime|Tauri" "$OUT/logcat.txt" | tail -n 80 || true
# the run's own log is hard to get at from some places, so on a failure the last lines go in a note too
if [ "$fails" -gt 0 ]; then
  {
    echo "== media session =="; grep -A3 "package=$PKG" "$OUT/media_session.txt" | head -n 8
    grep -iE "media button session|Media key|Sessions Stack" -A2 "$OUT/media_session.txt" | head -n 8
    echo "== log =="; grep -E "Sono|RustStdoutStderr|AndroidRuntime|MediaSessionService|MediaButton|$PKG" "$OUT/logcat.txt" | grep -viE "dex2oat|PackageManager|AudioMediaPlayerWrapper" | tail -n 40
  } | cut -c1-220 > "$OUT/summary.txt"
  echo "::warning title=Phone test log::$(sed -e 's/%/%25/g' "$OUT/summary.txt" | awk '{printf "%s%%0A", $0}')"
fi

adb shell am force-stop "$PKG" # so it isn't in the way of whatever gets tried next
echo "$fails check(s) failed"
exit $((fails > 0))
