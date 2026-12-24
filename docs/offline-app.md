# Sono Offline

A second Android app made from the same code: your music and nothing else.

- It **opens straight on your library**. No tabs along the bottom, no Cipher, no Discover, nothing to set up.
- It **can't go online**. It doesn't even ask Android for permission to use the internet, so Android itself keeps it off, whatever the app tries.
- Play buttons laid out like Spotify's, a straight progress bar, and one smooth screen from top to bottom.
- Fixing song info (one song or lots at once), playlists, the queue, the sleep timer, `.lrc` lyrics and the visualizer all work. Themes is in Settings (the gear), where you can still take buttons away or change colours.

## Installing it (Android 8 or newer)

Open **[Sono-Offline-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-Offline-android.apk)** on your phone, tap the download, then **Install**. The rest is the same as for [normal Sono](phone.md#installing-it-android-8-or-newer).

It's an app of its own, with a light icon and the name **Sono Offline**. You can have it next to normal Sono, and neither touches the other. That also means they don't share songs: add yours in Sono Offline with **Add songs**, even if they're already in normal Sono.

## Updating it

It can't go online, so it can't tell you when there's a new version. Every Sono release comes with a new Sono Offline too. To update, open the link above again (or **Settings → Get the newest in my browser**) and install it over the old one. Your songs and settings stay.

## Building it

Set `TAURI_SONO_OFFLINE=1` and build as usual ([what you need first](phone.md#building-it-yourself)):

```sh
cd app && TAURI_SONO_OFFLINE=1 npm run tauri android build -- --apk --target aarch64
```

| where | what the setting changes |
|---|---|
| `crates/sono-core/src/net.rs` | offline mode is on from the start and can't be turned off (`ALWAYS_OFFLINE`) |
| `app/src/lib/standalone.ts` | the interface comes as "Just my library", without its online parts and Cipher |
| `app/src-tauri/gen/android/app/src/offline` | the app's name and icon, and the internet permission taken out |

To see its interface in a browser: `TAURI_SONO_OFFLINE=1 npm run dev`, then open `/dev/mock.html?screen=library`.
