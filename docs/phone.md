# Sono on your phone

## Installing it (Android 8 or newer)

1. On your phone, open **[Sono-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-android.apk)**. It downloads.
2. Tap the download. The first time, Android asks whether your browser may install apps: tap **Settings**, turn on **Allow from this source**, then go back.
3. Tap **Install**. Sono is in your app list.

Android may also show a "Play Protect" box because Sono isn't from the Play Store. Tap **More details → Install anyway**.

**Updating:** Sono tells you when there's a new version. Tap **Update now**, the browser downloads it, tap it, **Update**. Your songs and settings stay.

**Uninstalling:** press and hold Sono's icon → **Uninstall**. Everything Sono saved (songs you added, downloads, playlists, settings) goes with it, because it all lives inside the app, unless you tick **Keep app data** in the box that asks (Android 10 and newer). Then it's all there again when you install Sono the next time.

## What's different from the computer app

- The bar along the bottom replaces the sidebar. **Themes** is in Settings.
- **Library → Add songs** picks songs from your phone. Phones don't let apps read whole folders, so Sono keeps its own copy of each song you add (that's also why uninstalling leaves nothing behind, unless you choose to keep it).
- **Themes → Just my library → Use it** turns Sono into only your music: it opens on your library with no bar along the bottom, stays offline, and has Spotify-like play buttons. The status bar and the bottom of the screen are the same colour as the page.
- Want that and nothing else? **[Sono Offline](offline-app.md)** is an app of its own that comes that way and can't go online at all.
- **Edit info** (long-press a song, or **Select** a few) changes the names inside Sono's copy of the songs. The originals in your Files app stay as they were. (Want the originals changed? [Sono Offline](offline-app.md) does that.)
- **Discover** downloads go into Sono, ready to play offline.
- **Cipher** works the same: pick a song to look inside, or to hide a message in, and save the result wherever you like.
- **Playing in the background** works like any music app: lock your phone and it keeps going. A "now playing" notification shows the song with previous / play-pause / next, and the same buttons are on the lock screen. Headphone and Bluetooth buttons work too.
- **Other sounds**: Sono turns itself down under short ones (a direction, a notification) and fades out for calls and other apps. After a call it fades back in. After another app's sound it does too if that took under a minute; longer than that, press play when you want it back.
- Android's player (in your notifications and on the lock screen) has **Sono's wave** over the cover, in the cover's colours. Android draws that player itself and doesn't let apps animate in it, so Sono hands it a new picture twice a second, as loud as the music is, and Android blends one into the next: it glides rather than dances. The picture also drifts very slowly from side to side; the player around it can't move, that part is Android's. It only does that while the screen is on and not in battery saver. **Settings → On your phone** turns it off.
- **Widgets:** Settings → On your phone → **Add player**, **Add cover** or **Add black and white** (or hold an empty spot on your home screen, tap **Widgets**, find Sono). Black and white is the player again, all in soft grays, cover included. Both players have previous, play and next, and a slider: Android doesn't let widgets have one you can drag, so tap anywhere along it to jump there. Drag a player taller and it gets bigger, wave included. The wave there slides along as smoothly as your screen can draw it, and gets taller and lower with the music (on Android 11 and older it's a little simpler). On Android 12 and newer the widgets also sway slowly while music plays (not in battery saver, and not if you've turned animations off on your phone). If Sono isn't running, the play button opens it and carries on with your last song.
- Sono **pauses by itself** for phone calls (and carries on after), when another app starts playing, and when you unplug your headphones.
- The **back button** closes whatever's open (a menu, an album, a playlist), then goes back to the screen Sono opens on, and only then leaves Sono.
- **Swipe the song sideways** (on Listen, or on the little player at the bottom of other screens) to skip to the next or previous one. **Long-press** any song for its menu.
- The **moon** next to the speed sets a sleep timer; it keeps counting with the screen off and fades the music out at the end.
- Turn your phone **sideways** and Listen puts the visualizer on one side and the controls on the other.
- Settings → **Storage** shows how much room Sono takes, and clears the stream cache.
- The volume slider is hidden in Just my library, since your phone has volume buttons. **Themes → Buttons and tabs → Volume** brings it back.
- Swiping Sono away from your recent apps stops the music.
- No terminal version.

**How much space:** the download is about 19 MB. Songs you add or download count on top, and Sono keeps up to 300 MB of recently streamed songs so they start instantly next time (it tidies that up by itself).

## Not yet

- **iPhone.** The code is ready for it, but building an iPhone app needs a Mac, and installing it anywhere needs an Apple developer account ($99 a year).

## For whoever runs the repository: the signing key

Android only installs an update when it's signed with the same key as the version already on the phone. So releases are signed with one key that's kept in the repository's secrets, and a release only gets `Sono-android.apk` once those are there:

| secret | what |
|---|---|
| `ANDROID_KEYSTORE` | the key file, base64 encoded (`base64 -w0 sono-release.jks`) |
| `ANDROID_KEY_PASSWORD` | its password |
| `ANDROID_KEY_ALIAS` | `sono` |

Keep a backup of the key file. Lose it and everyone would have to uninstall and reinstall to get updates. Without the secrets, builds use Android's throwaway debug key, which is fine for trying things.

## Building it yourself

You need what the desktop build needs, plus [Android Studio](https://developer.android.com/studio) (for the Android SDK and NDK) and Java 17 or newer. Then:

```sh
rustup target add aarch64-linux-android
export ANDROID_HOME=~/Android/Sdk NDK_HOME=~/Android/Sdk/ndk/<version>
cd app && npm ci
npm run tauri android dev                                # runs on a plugged-in phone or the emulator
npm run tauri android build -- --apk --target aarch64    # the .apk, in src-tauri/gen/android/app/build/outputs/apk
```

Every pull request also builds the `.apk` on GitHub: open the run's **Summary**, and it's under **Artifacts**.

The Android project lives in `app/src-tauri/gen/android` (Sono's icon, the minimum Android version, the signing setup). Phone-only Rust code is in `app/src-tauri/src/phone.rs` and `crates/sono-core/src/net.rs`; the interface checks `phone` from `app/src/lib/platform.ts`.
