# Sono Offline

A second Android app made from the same code: your music and nothing else.

- It **opens straight on your library**. No tabs along the bottom, no Cipher, no Discover, nothing to set up.
- It **can't go online**. It doesn't even ask Android for permission to use the internet, so Android itself keeps it off, whatever the app tries.
- It shows **all the music on your phone**, where it is. Nothing is copied, and new songs show up by themselves.
- It **edits the real files**: rename an artist or album like a folder, merge albums, or change many songs at once, and every other player on the phone sees the new names too.
- Play buttons laid out like Spotify's, a straight progress bar, and one smooth screen from top to bottom.
- Playlists, the queue, the sleep timer, lyrics that are saved inside your songs and the visualizer all work. (A song without any has no lyrics button: nothing gets looked up online.) Themes is in Settings (the gear), where you can still take buttons away or change colours.

## Installing it (Android 8 or newer)

Open **[Sono-Offline-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-Offline-android.apk)** on your phone, tap the download, then **Install**. The rest is the same as for [normal Sono](phone.md#installing-it-android-8-or-newer).

On your phone it's simply called **Sono**, with the same dark icon as normal Sono ("Sono Offline" is only what this page and the download call it). It's an app of its own: you can have both, and neither touches the other. **Settings** says which one you're in. Songs you added to normal Sono are copies inside it, so they don't show up here; the ones on your phone do.

## Your music

The first time, tap **Show my music**. Android asks if Sono may see your music and audio: tap **Allow**. That's once.

Anything shorter than 30 seconds is left out: that's voice notes and game sounds, not songs.

If a song is somewhere Android doesn't count as music, or is that short, **Pick songs** (also in Settings) keeps a copy of it in Sono instead.

## Renaming an artist or album

Open the album and tap its name, or the artist's name. Type the new one and tap **Save**. For an artist you can pick **This album** or **Everywhere**; guests on a song keep their names. (Also in the menu when you hold an album or a song.)

## Merging albums

Say some songs of one album ended up as an album of their own:

1. Hold the album (or open it and tap ⋯), then **Merge with another album** and pick which one. Or tap **Select**, tap the albums, then **Merge**.
2. Tap the album that should stay, then **Merge**.

All the songs are in that album from then on, with its name, artist, year and cover, in the files too. Changed your mind? Tap **Undo** right after, or later ⋯ → **Undo the merge**: every song gets back what it said before, cover included.

Songs of one album that only differ in their guests ("A", "A, B", "A feat. C") are one album without merging.

## Changing many songs at once

1. In Library, tap **Select** and tap the songs or albums. **All** takes everything on screen (search first to narrow it down).
2. Tap **Edit info**, fill in what should change, and tap **Save**. Boxes you leave alone change nothing.
3. Android asks "Allow Sono to modify these audio files?". Tap **Allow**. It's one question for the whole batch, but it comes back for each batch: that's Android's rule for files an app didn't make itself, and no app can skip it on its own. (Android 8 to 10 don't ask.)

The change goes into the files themselves; the music in them isn't touched. Each song is finished and checked first, with a copy of the original kept until it has worked. If the phone dies in the middle, Sono puts that song back the next time you open it.

What can't be changed: kinds of files that don't hold this information or that Sono can't read, and on Android 8 and 9, songs on an SD card. Those are left alone and Sono tells you which ones.

## Updating it

It can't go online, so it can't tell you when there's a new version. Every Sono release comes with a new Sono Offline too. To update, get **Sono-Offline-android.apk** from the [newest release](https://github.com/Fan-07/sono/releases/latest) (or tap **Settings → Get the newest in my browser**) and install it over the old one. Your songs and settings stay.

## Building it

Set `TAURI_SONO_OFFLINE=1` and build as usual ([what you need first](phone.md#building-it-yourself)):

```sh
cd app && TAURI_SONO_OFFLINE=1 npm run tauri android build -- --apk --target aarch64
```

| where | what the setting changes |
|---|---|
| `crates/sono-core/src/net.rs` | offline mode is on from the start and can't be turned off (`ALWAYS_OFFLINE`) |
| `app/src/lib/standalone.ts` | the interface comes as "Just my library", without its online parts and Cipher |
| `app/src-tauri/src/phone_music.rs` and `PhoneMusic.kt` | the phone's own songs, played and edited where they are |
| `app/src-tauri/gen/android/app/src/offline` | the app's name, the internet permission taken out and the music permission put in |

To see its interface in a browser: `TAURI_SONO_OFFLINE=1 npm run dev`, then open `/dev/mock.html?screen=library`.
