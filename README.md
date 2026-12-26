<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">Sono</h1>

<p align="center">a music player that can also hide secret messages inside songs.<br>you can't really hear them, but they show up when you look at the song's spectrogram.</p>

<p align="center"><img src="docs/listen.png" width="820" alt="Sono playing a song, with a dot-matrix visualizer"></p>

Sono started as a normal music player: library, albums, queue, and a dot-matrix visualizer that's honestly the main character. Then it got a second job. Type a message (or pick a file), choose a song, and Sono tucks it into the music as tiny tones way up high where your ears barely care. Lock it with a passphrase if you want, and send the song to someone.

On their end, Sono draws the song as a picture (time going right, pitch going up, loudness as brightness) and puts dotted red boxes around anything hidden. Click reveal, type the passphrase, and the message comes back. It's a desktop app for Linux, macOS and Windows (and there's an Android version), and it comes with a terminal version too. It also plays free music from open online libraries, with no ads and no account.

## See it move

<p align="center"><img src="docs/gifs/listen.gif" width="800" alt="The dot-matrix visualizer dancing along to a song"></p>
<p align="center"><sub>the visualizer, doing its thing</sub></p>

<p align="center"><img src="docs/gifs/discover.gif" width="800" alt="Typing an artist's name in Discover and getting songs back right away"></p>
<p align="center"><sub>searching the free online library as you type</sub></p>

<p align="center"><img src="docs/gifs/cipher.gif" width="800" alt="Opening a song in Cipher, seeing the hidden copies boxed in red, and revealing the message"></p>
<p align="center"><sub>finding a hidden message in a song and reading it</sub></p>

<p align="center"><img src="docs/gifs/themes.gif" width="800" alt="Flipping through the preset themes, then the player in the Rose theme"></p>
<p align="center"><sub>trying on themes</sub></p>

## What's new: full songs, no 30s previews, optional FLAC

- **No more 30-second previews.** Preview playback is completely removed — Deezer and iTunes are now used only for clean metadata, artist identity, and cover art, while playback always resolves to a full track (your own library file, JioSaavn, YouTube Music, optional TIDAL FLAC, or the free libraries).
- **Direct full YouTube Music playback.** InnerTube now fetches and caches `visitorData` and `signatureTimestamp` and tries `VISIONOS` first, playing full AAC streams directly on desktop and mobile with no `yt-dlp` required (`yt-dlp` stays as a desktop backup).
- **Optional TIDAL Lossless (FLAC).** Turn on the **TIDAL Lossless (FLAC)** toggle in Discover's Sources panel (off by default) — with an optional custom `hifi-api` proxy URL — to stream and download lossless `.flac` when available, falling back cleanly to JioSaavn 320 kbps AAC or YouTube Music.
- **Your own songs always win first.** If a song is already in your library, your local file plays instead, tagged **Your library**. Playlists pick this up too, even for songs you add later.
- **Songs run into each other.** When a song ends, the next one comes in the way that suits the two: under a fade-out, on the beat when the tempos match, right after a clean ending, or untouched when an album runs on. Turn it off in **Settings → Playback**.
- **Lyrics.** The lyrics button on Listen shows the song's words, line by line as they're sung. Tap a line to jump there. They come from a `.lrc` file next to your song, or from [LRCLIB](https://lrclib.net), and are saved so they work offline.
- How it fits together: [docs/sources.md](docs/sources.md).

## Install

Pick your system. Each one is a single step, and nothing gets compiled, so it takes about a minute.

### Linux (any distro)

Paste this into a terminal and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

It works out which Linux you have and installs Sono the normal way for it, along with anything Sono needs. It may ask for your password. Here's what it does on each one, in case you're curious or want to do it by hand:

| you're on | what the command does | by hand, from the [releases page](https://github.com/Fan-07/sono/releases/latest) |
|---|---|---|
| **Arch**, Manjaro, EndeavourOS, CachyOS | installs the `sono-bin` package with pacman | download `sono-bin-x.y.z-1-x86_64.pkg.tar.zst`, then `sudo pacman -U` it |
| **Ubuntu**, Debian, Mint, Pop!_OS, Zorin | installs the `.deb` with apt | download `Sono_x.y.z_amd64.deb`, then `sudo apt install ./Sono_*_amd64.deb` |
| **Fedora**, openSUSE | installs the `.rpm` with dnf or zypper | download `Sono-x.y.z-1.x86_64.rpm`, then `sudo dnf install ./Sono-*.rpm` |
| **anything else** (Void, Alpine, NixOS, Gentoo…) | puts the AppImage in your home folder and adds Sono to your app menu, no password needed | download `Sono_x.y.z_amd64.AppImage`, `chmod +x` it and double-click |

Sono needs a 64-bit PC (x86_64). On Arch you can also build the package yourself from a clone: `cd packaging/arch && makepkg -si`. It just repacks the release, so it takes seconds.

### Windows 10 / 11

Download **[Sono-windows-setup.exe](https://github.com/Fan-07/sono/releases/latest/download/Sono-windows-setup.exe)** (always the newest version) and run it. No admin rights needed. Windows might show a blue "unknown publisher" box because the installer isn't code-signed (that costs money): click **More info**, then **Run anyway**.

### Android phone

On your phone, open **[Sono-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-android.apk)**, tap the download, then **Install** (Android asks once to allow installs from your browser). Needs Android 8 or newer. Updating, uninstalling and what's different on a phone: [docs/phone.md](docs/phone.md). It comes with two home screen widgets, a player and a cover, with Sono's wave moving in them.

**Only want your own music?** **[Sono Offline](https://github.com/Fan-07/sono/releases/latest/download/Sono-Offline-android.apk)** is a separate app that opens straight on your library, has no Cipher or Discover, and can't go online at all. It shows the music that's already on your phone and can fix the artist or album of lots of those files at once. You can have both. How it works and how to update it: [docs/offline-app.md](docs/offline-app.md).

### macOS 11 or newer

Open **Terminal** (press ⌘ Space, type `terminal`, press Enter), paste this and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

Yes, the same line as Linux. Sono lands in your Applications folder (open it from Launchpad or Spotlight like any app) and the `sono` command goes on your PATH. No password, and nothing to click through. It's one app for every Mac: Apple Silicon (M1 and newer) and the older Intel ones both run it natively.

**Rather not use Terminal?** Download **[Sono-mac.dmg](https://github.com/Fan-07/sono/releases/latest/download/Sono-mac.dmg)**, open it and drag Sono into Applications. The first time you open it, macOS says it "can't check it for malicious software", because Sono isn't signed by Apple (that costs $99 a year). That's expected. To open it anyway:

1. Right-click (or Control-click) Sono in Applications and pick **Open**.
2. Click **Open** in the box that pops up.

On macOS 15 (Sequoia) and newer that box has no Open button. Click **Done**, then go to System Settings → Privacy & Security, scroll down to "Sono was blocked", and click **Open Anyway**. Or paste `xattr -dr com.apple.quarantine /Applications/Sono.app` into Terminal. You only do this once; after that it opens normally. (The Terminal line above skips all this.)

### iPhone

Not yet, sorry. An iPhone app needs a paid Apple developer account to install anywhere but the builder's own phone.

---

Either way you get **Sono** in your app menu (Launchpad on a Mac), plus its terminal version, the `sono` command (on Windows, open a new terminal after installing). Only want the terminal version? Grab `sono-terminal-only-…` from the releases page and put `sono` somewhere on your PATH.

<details>
<summary>Install script options</summary>

Put them after `sh -s --`, like `curl -fsSL …/install.sh | sh -s -- --user`.

- `--user` (Linux) puts Sono in your home folder (AppImage) even when your system has a package manager, no password needed
- `--version v1.4.0` installs that version instead of the newest
- `--from Sono_1.4.0_universal.dmg` (macOS) installs from a .dmg you already downloaded

</details>

### Updating

Sono looks for a new version when it starts, and every few hours while it's open (you can turn that off in Settings). When there's one, a small card shows up in the corner and a red dot appears on **Settings**. Click **Update now**, either on the card or in Settings → Updates.

- **Linux:** Sono installs the update itself. It may ask for your password in a pop-up, and then offers to restart. You can also run `sono update` in a terminal.
- **macOS:** Sono swaps itself for the new version (no password) and offers to restart. `sono update` in Terminal does the same.
- **Windows:** the new installer opens, and you click through it.

### Uninstalling

**Linux and macOS:** paste this into a terminal.

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/uninstall.sh | sh
```

It shows what it found and asks once, then removes the app, the `sono` command, the menu entry and icon (on a Mac: Sono.app and everything Sono kept in `~/Library`), and Sono's settings, library list and cache. It never touches your music, or a copy of Sono's source code if you have one. Put `-s -- --keep-data` after `sh` to keep your settings for a later reinstall.

**Windows:** Settings → Apps → Sono → Uninstall, and tick "Delete the application data".

**Mac, by hand:** drag Sono from Applications to the Bin. That leaves its settings behind in `~/Library/Application Support/io.github.fan07.sono` (a few KB); the script above clears those too.

### How much space it takes

| what | size |
|---|---|
| the download (Linux package) | about 8 MB |
| **Sono installed** (the app and the `sono` command) | **about 21 MB** (app 15 MB, `sono` command 5.6 MB) |
| the AppImage, if Sono went into your home folder | about 84 MB (it carries its own copies of the libraries) |
| the Windows installer download | about 6 MB |
| the Mac download (`Sono-mac.dmg`) | about 16 MB |
| **Sono installed on a Mac** (`Sono.app`, with `sono` inside) | **about 35 MB** (it holds both an Apple Silicon and an Intel copy, so it runs natively on any Mac) |
| the Android app (`Sono-android.apk`) | about 15 MB |
| your settings and library list | a few KB |

Sono draws its window with your system's web view (WebKitGTK on Linux, WebView2 on Windows, Safari's WebKit on a Mac, which every Mac has). Most desktops already have it. If yours doesn't, the installer adds it: on a bare Ubuntu 24.04 with nothing graphical installed, that was about 177 MB of extra libraries.

## The app

Everything is in the rail on the left. Nothing important is hidden in menus. Don't want all of it? [Take away the parts you don't use](#make-it-yours).

| screen | what happens there |
|---|---|
| **Listen** | what's playing, the visualizer (dots on computers, a flowing wave in the cover's colours on phones; swap it in Themes), the wiggly progress bar, Up next. drop files anywhere to play them. the **lyrics** button swaps the visualizer for the song's words, following along line by line when they're timed (tap a line to jump there) |
| **Library** | add a music folder once and Sono sorts it into albums (nothing gets copied or moved). **Downloads** keeps every downloaded song, album, and playlist in its own tab, separated by **Songs**, **Albums**, and **Playlists**, with per-song controls and one-tap **New offline playlist**. right-click a song for **Play next** / **Add to queue** / **Edit info**. **Select** picks lots of songs at once ([fixing song info](#fix-song-info-one-or-a-hundred-at-once)) |
| **Discover** | the free public library, searched like Spotify: results show up while you type (each library's songs as soon as it answers), with a **top result**, songs, artists, albums and your own songs, and chips to show just one kind. typos, accents and half-typed words are fine; the real artist is the top result (not a same-named account), their actual songs come first, then covers and remixes, then the rest; re-uploads like "type beat", sped up and 8D sink to the bottom. **Recent searches** and **Recently played** stay until you remove them (× on each, or clear all). songs start playing in a second or two, while they download. download anything the artist allows (most do). put a few words in **Your taste** (like `lofi, jazz, Bonobo`) and **For you** picks songs to match. **Ctrl+K** (or `/`) jumps to search |
| **Library → Playlists** | make playlists with a name, an emoji or your own picture, and a description. mix your own files with songs from Discover, drag to reorder. **Import** turns a public Spotify or YouTube Music playlist link (or a pasted list of songs, or a CSV export) into a Sono playlist. it shows up right away and the songs get found one by one while you keep using Sono, then it tells you how many songs play in full or weren't found |
| **Cipher** | **Hide**: pick a song, write a message, save. **Reveal**: open a song and see what's in it |
| **Themes** | make Sono look your way: a one-tap **Just my library** version, which buttons and tabs show, the player's look, animations, ready-made themes (Midnight, Synth, Forest, Ocean, Paper…), your own colours, a background picture, fonts, window see-through, clock and now-playing widgets in the sidebar, and every visualizer setting. there's even a custom CSS editor if you want to go all the way. every section has its own **Reset** |
| **Settings** | light / dark / follow the system, **Offline mode**, your music folders, **Updates**, and whether `sono` is installed |

**Player controls:** drag along the progress bar (or the visualizer) to jump around, change the speed anywhere from 0.1× to 10× (like a record player, so the pitch moves with it), and the volume pops out of the mini player on every screen. Swipe left-to-right on the right half of the screen to go back a step. The visualizer auto-adjusts to any screen size. Press **F**, or the button at the top right of Listen, for a fullscreen visualizer. The moon next to the speed sets a **sleep timer**: the music fades out and pauses after 5 minutes to 1.5 hours, or when the song ends.

### Offline mode

**Settings → Offline mode → On** and Sono immediately cuts off the internet: every in-flight request and download stops, **Discover**, **Cipher**, updates, transfers, and other online-only controls disappear completely, and every connection in the app is refused until you turn it off. Your own songs, downloaded albums, downloaded playlists, and **Library → Downloads** keep playing like always. (`sono update` in a terminal is separate: that only goes online when you run it.)

### Fix song info, one or a hundred at once

In **Library**, tap **Select** and pick songs or whole albums (Shift-click takes everything in between, **All** takes the lot), then **Edit info**. Change the album, artist, album artist, year or genre for all of them together. Fields you don't touch stay how they were. For a single song you can change the title too: right-click it (or ⋯) → **Edit info**.

Just a name? Open the album and click the album's or artist's name, type the new one, save. **Merge** (⋯ on an album, or Select a few) turns several albums into one: the songs take over the name, artist and cover of the one you keep, and you can undo it.

It's written into the music files themselves (MP3, FLAC, M4A, OGG, Opus and WAV), so other apps see the new names too. Sono edits a copy first and swaps it in only when that worked, so a crash halfway can't wreck a song. On a phone, normal Sono changes its own copy of the song, not the original in your Files app; **[Sono Offline](docs/offline-app.md)** changes the originals.

### Make it yours

All of this is in **Themes**, and it happens the moment you tap it.

- **Just my library**: one tap and Sono opens straight on your music. No tabs, no Cipher, no Discover, offline mode on, smooth edges, and play buttons laid out like Spotify's. **Go back** puts everything back how you had it.
- **Buttons and tabs**: every button has a label. Tap a label and the button is gone, tap again and it's back. Took away Themes itself? **Settings → Bring it back**. (There's always one way left into Settings, so you can't lock yourself out.)
- **Open Sono on** picks the first screen, **Rename the tabs** calls them whatever you like, and there are sliders for cover size and rounded corners. **Page edges → Smooth** makes the page and the bars one colour.
- **Player**: Sono's buttons, Spotify-like ones or wide ones, a wiggly or straight progress bar, and the visualizer or the album cover as the big picture.
- **Animations**: lively, calm or off.

<p align="center"><img src="docs/just-my-library.png" width="820" alt="Sono on a phone with Just my library on: the library with no tab bar, the player with Spotify-like buttons, and the Themes screen where buttons are switched on and off"></p>

<p align="center"><img src="docs/cipher.png" width="820" alt="The Cipher screen: a spectrogram with four hidden copies outlined in red, and the revealed message"></p>

**Where the music comes from:** [YouTube Music](https://music.youtube.com) via InnerTube (using `visitorData`, `signatureTimestamp`, and `VISIONOS`-first resolution inspired by [Convx](https://github.com/cosmictaserdev-creator/Convx)) provides full-length tracks across songs, albums, artists, and playlists directly on desktop and mobile, with no ads, account, or API key. Stream URLs are resolved fresh when you play and probed past the first 1.5 MB so capped streams are skipped; on desktop, when YouTube bot-gates or caps direct unauthenticated clients, Sono falls back to [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) when installed. [JioSaavn](https://www.jiosaavn.com) provides direct 320 kbps AAC streams everywhere (including Android), and an opt-in **TIDAL Lossless (FLAC)** toggle (off by default, with optional custom `hifi-api` proxy URL in Discover's Sources panel) tries lossless `.flac` first. Alongside those, Sono also searches [Audius](https://audius.co), [Openverse](https://openverse.org), [ccMixter](https://ccmixter.org), the [Internet Archive](https://archive.org/details/audio) and, if you paste a free key in Discover's settings, [Jamendo](https://www.jamendo.com) — you can toggle any source in Discover's settings.

**Who's who comes from a catalog:** Sono also asks [Deezer's free public API](https://developers.deezer.com) (no key, no account) who the real artists are, what their real songs are and how popular each one is. That's what puts the real Weezer on top when you search "weezer", their actual songs first, then covers and remixes, then everything else. Catalog matches automatically resolve to full-length tracks (keeping the catalog's clean metadata and cover art); your own library files always win first (**Your library**), and 30-second preview playback is disabled — if no full track is found, the song is marked unavailable rather than playing a 30-second clip.

**Lyrics** come from a `.lrc` file next to your song if there is one, else from [LRCLIB](https://lrclib.net), a free, open lyrics library. Once found they're kept, so they show offline too. How Sono's music sources fit together: [docs/sources.md](docs/sources.md).

**Imported playlists** (a Spotify or YouTube Music link, or a pasted list or CSV) are read as song names. Each song is matched to the catalog's real version (by ISRC code when there is one, else by name, artists, version and length), then to a full track on optional TIDAL FLAC, JioSaavn (direct 320 kbps AAC, works everywhere including Android), or YouTube Music, falling back to the free libraries. Afterwards the playlist says how it went, and **Find full songs** retries anything still unmatched. A Spotify link brings in the whole playlist (read the way Spotify's own web player does, like other free players such as Riff; only names, never audio). If Spotify ever blocks that, Sono brings in the first 100 songs and says so; then export a CSV at [exportify.net](https://exportify.net) and paste it in.

**Move to another device** (in Settings) puts your playlists, recent searches and played songs under a short code like `K7QM-2XPA`. Type it on your other device to bring them in. No account. Codes last a week. How the catalog, ranking and codes work: [docs/catalog.md](docs/catalog.md).

Downloads land in `Music/Sono` and appear in **Library → Downloads** (separated by Songs, Albums, and Playlists) so you can play them offline or build your own offline playlists.

Media keys work, and Sono shows up in your system's media controls (GNOME, KDE, waybar, `playerctl`, the Windows volume flyout, the Mac's Now Playing in Control Center and the menu bar, and AirPods taps). Close it and it reopens on the same song, same spot, paused.

On a Mac, Sono behaves like a Mac music app: the red button only hides the window and the music keeps going (click Sono in the Dock to bring it back, ⌘Q to really quit), the menu bar has a **Controls** menu (⌘→ / ⌘← for next and previous, ⌘↑ / ⌘↓ for volume, ⌘L for the song that's playing, ⌘F to search, plus shuffle, repeat and a sleep timer), and you can drop songs on Sono's Dock icon, or right-click a song in Finder → Open With → Sono, to play them.

And if a song you're playing has a message hidden in it, a little red dot shows up saying so. click it to go read it.

The graph in Cipher is fully poke-able. Scroll to zoom, drag to move around, hover for exact time/pitch/loudness, click a red box to zoom into it, and double-click to see the whole song again. Flip to **Log** if you want the low end spread out like a piano.

## The terminal version

Sono is the app. The `sono` command is a smaller extra that comes with it: same engine, no window, for people who live in a terminal. `sono` on its own (or with files) is a full-screen player with the same dot-matrix look.

| command | does |
|---|---|
| `sono song.mp3 more/ music/` | plays files and folders. `space` pause, `←→` seek, `v` switch view, `?` all keys |
| `sono hide song.mp3 -m "meet at nine" --lock` | hides a message, asks for a passphrase, writes `song.sono.wav` |
| `sono hide song.flac -f secret.pdf` | hides a whole (small) file instead |
| `sono reveal song.sono.wav` | prints the message, or saves the file. pipe it wherever |
| `sono scan song.sono.wav` | lists hidden stuff without opening it |
| `sono graph song.sono.wav` | interactive spectrogram right in the terminal (`r` reveals) |
| `sono graph song.sono.wav -o pic.png` | saves the spectrogram as a picture, like the one below |
| `sono capacity song.mp3` | how much fits |
| `sono update` | updates Sono (the app and this command) to the newest version |

Scripts can set `SONO_PASSPHRASE` so nothing gets typed. `sono <command> --help` explains every flag.

<p align="center"><img src="docs/graph-cli.png" width="820" alt="A PNG from sono graph: four hidden copies boxed in red, and the word HELLO drawn as dots"></p>

## How the hiding works

The message gets chopped into bits, and each bit becomes a pair of tones: the top one ringing means 1, the bottom one means 0. Sixty-two tones play at once in a narrow band (15–19 kHz by default), about 21 rows of bits a second, after Sono first scoops the music out of that band so the two don't fight. Error correction (Reed-Solomon) fixes bits that get smudged, and the whole thing is written up to 4 times across the song in case part of it gets cut.

With a passphrase it's encrypted first (XChaCha20-Poly1305, key stretched with Argon2id), so even someone who finds the tones just gets noise. Without one, anyone with Sono can read it. That's fine for fun, but not for real secrets. You can also *draw* visible text or a small picture into the spectrogram (`--ink "hi"`, or "Draw in the graph" in the app). That part isn't hidden at all, it's more of a signature.

| knob | options | what it changes |
|---|---|---|
| strength | subtle / **balanced** / strong | louder tones survive rougher handling but are easier to hear |
| band | **high** 15–19k / mid 10–14k / low 5–9k | lower survives worse MP3s, but you start hearing it |
| lock | off / passphrase | encryption. forget the passphrase and it's gone, nobody can recover it |

| survives | doesn't |
|---|---|
| WAV, FLAC, 320k MP3 (tested) | low-bitrate MP3s on the high band (try mid or low) |
| volume changes, a bit of noise, trimming the ends | phone calls, speakers into a mic, most social media re-encoding |
| resampling to a different sample rate | pitch shifting or speeding the song up |

Roughly 4 KB fits per minute of music, so texts are easy, files need to be small. Output is always WAV because re-compressing is exactly what smudges the tones.

## Build it yourself

This part is for working on Sono's code. To just use Sono, the install command above is much quicker: building from source compiles a few hundred libraries, takes 5+ minutes, and leaves several GB in `target/` (`cargo clean` frees it).

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 20+. On Linux you also need the WebKit and ALSA dev packages (`sudo apt install libwebkit2gtk-4.1-dev libasound2-dev librsvg2-dev`, or `webkit2gtk-4.1 alsa-lib` on Arch). On Windows you need the "Desktop development with C++" part of Visual Studio Build Tools. On a Mac you need Apple's command line tools (`xcode-select --install`). On desktop, [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) is used as a fallback for YouTube Music playback when direct InnerTube streams are bot-gated or capped (optional otherwise).

```sh
git clone https://github.com/Fan-07/sono && cd sono/app
npm ci
npm run tauri dev       # opens the app and reloads as you edit. the quickest way in
npm run tauri build     # the real installers, in target/release/bundle (slow: it optimises everything)
```

On a Mac, `npm run tauri build` makes `Sono.app` and a `.dmg` for your kind of Mac. For the one-app-for-every-Mac build that releases ship, run `rustup target add aarch64-apple-darwin x86_64-apple-darwin` once, then `npm run tauri build -- --target universal-apple-darwin`.

`cargo run -p sono-cli -- --help` runs the terminal version from source.

**Releases happen by themselves.** Every push to `main` that changes more than text gets the next version number (1.3.0 → 1.3.1), its installers are built on GitHub, and once they're all there everyone's Sono offers the update, and every download link here gets the new one. If one of them fails to build, the version before it stays the newest until that's fixed. That takes about 20 minutes. A push that only touches README, `.md` files or `docs/` doesn't make a release, and neither does a push with `[skip release]` in its commit message. For a bigger jump, run `python3 scripts/set-version.py 1.4.0` and push that.

| folder | what's in it |
|---|---|
| `crates/sono-core` | the engine: decoding, playback, library, spectrograms, the hiding |
| `crates/sono-cli` | the terminal version (the `sono` command) |
| `app/src-tauri` | the app's Rust side (desktop and phone) |
| `app/src-tauri/gen/android` | the Android project around it ([docs/phone.md](docs/phone.md) has how to build it) |
| `app/src` | the interface (Svelte). `app/dev/mock.html` runs it in a browser with a fake backend |
| `packaging/arch` | the PKGBUILD behind the Arch package |
| `install.sh`, `uninstall.sh` | the one-line Linux installer and uninstaller |

On Windows, add `-- --config src-tauri/bundle-windows.conf.json` to the build command if you want the installer to carry the `sono` command too. `cargo test --workspace` runs the tests, and one of them really does push a message through an MP3 encoder (needs `ffmpeg`).

Fonts are [Doto](https://fonts.google.com/specimen/Doto) and [Inter](https://rsms.me/inter/), both under the SIL Open Font License. Sono itself is MIT, so do whatever, just don't blame me.
