<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">Sono</h1>

<p align="center">a music player that can also hide secret messages inside songs.<br>free, no ads, no account. for Linux, Windows, Mac and Android.</p>

<p align="center"><a href="#install"><b>Install</b></a> · <a href="#on-your-phone">On your phone</a> · <a href="#secret-messages">Secret messages</a> · <a href="docs/guide.md">Everything it can do</a></p>

<p align="center"><img src="docs/hero.webp" width="900" alt="Sono on a computer, playing Let It Happen by Tame Impala with its wave in the cover's colours, next to Sono on a phone showing the album library"></p>

Sono started as a normal music player: your library, albums, playlists, and a visualizer that's honestly the main character. Then it got a second job. Type a message, pick a song, and Sono tucks it into the music as tiny tones way up high where your ears barely care. Send the song to a friend and their Sono finds the message and reads it.

## See it move

<p align="center">
  <img src="docs/gifs/listen.gif" width="76%" alt="The dots visualizer dancing along to Feel Good Inc. by Gorillaz on a computer">
  <img src="docs/gifs/phone.gif" width="22%" alt="The wave visualizer on a phone, in the colours of the album cover">
</p>
<p align="center"><sub>left: dots. right: the wave, which takes its colours from the album cover. you start with the wave, swap it in Themes.</sub></p>

## What's in it

### All your music, sorted

Add your music folder once and Sono sorts it into albums. Nothing gets copied or moved. Wrong artist or album name? Fix [one song or a hundred at once](docs/guide.md#fix-song-info-one-or-a-hundred-at-once).

<p align="center"><img src="docs/library.webp" width="820" alt="The Library screen: rows of album covers, with the song that's playing along the bottom"></p>

### Songs you don't have yet

**Discover** starts with mixes made for you, stations, new releases and playlists, picked from what you play.

<p align="center"><img src="docs/discover.webp" width="820" alt="The Discover screen: your playlists and artists on top, then mixes made for Fawn and stations built around artists like Tame Impala, Weezer and Radiohead"></p>

Or just search. It answers while you type, typos and all, and even finds a song from a line of its lyrics. Play a song right away, or download it for later. There's live radio and hours-long mixes too. [Where the music comes from](docs/sources.md).

<p align="center"><img src="docs/search.webp" width="820" alt="Searching for Weezer in Discover: the band on top with a play button, then a Weezer station and playlists, then their songs and albums"></p>

### Playlists, including the ones you already have

Mix your own files with songs from Discover. Paste a public **Spotify** or **YouTube Music** playlist link and Sono makes the same playlist for you. One tap downloads a playlist so it plays with no internet.

<p align="center"><img src="docs/playlists.webp" width="820" alt="The Playlists tab in Library: buttons to make or import a playlist, your own playlists, and two brought over from Spotify"></p>

### And the small stuff

- **Lyrics** that follow the song line by line. Tap a line to jump there, or read them in your own language.
- **Songs run into each other** instead of stopping and starting. Turn it off in Settings → Playback.
- **Liked songs**: tap the heart and the song is in a playlist of its own.
- **Your name and picture**, if you like. They stay on your device.
- **Speed** from 0.1× to 10×, and a **sleep timer** that fades the music out.
- **Offline mode**: one switch and Sono never touches the internet.
- Media keys, headphone buttons and your system's own music controls all work.
- **Move to another device** with a short code. Still no account.

The long version is in the [guide](docs/guide.md).

## On your phone

It's the same app, made to fit your hand. Swipe the song to skip it, lock the phone and it keeps playing.

<p align="center"><img src="docs/phone.webp" width="900" alt="Four phone screens: Discover, a song playing with the wave, lyrics lighting up word by word, and a playlist"></p>

There are three home screen widgets, a player, a cover and a black and white player, and Android's own player (in your notifications and on the lock screen) gets the wave too.

<p align="center"><img src="docs/widgets.webp" width="420" alt="Two of Sono's home screen widgets playing Alive by Pearl Jam: the player in the cover's colours, and the black and white one"></p>

[Get the Android app](#android-phone) · [more about Sono on a phone](docs/phone.md)

## Make it yours

Ten ready-made themes, or your own colours, fonts and background picture. Hide any button or tab you don't use.

<p align="center"><img src="docs/themes.webp" width="900" alt="The phone player in four themes: Ocean, Synth, Paper and Forest"></p>

<p align="center">
  <img src="docs/gifs/themes.gif" width="27%" alt="Tapping through the ready-made themes on a phone, the whole app changing colour each time">
  &nbsp;&nbsp;
  <img src="docs/just-my-library.webp" width="56%" alt="Sono with Just my library on: the library and the player, with no bar along the bottom">
</p>
<p align="center"><sub>left: trying on themes. right: <b>Just my library</b>, one tap that leaves only your own music.</sub></p>

[Everything you can change](docs/guide.md#make-it-yours)

## Secret messages

Pick a song, write something, save it. You can't really hear the difference. But open that song in **Cipher** and Sono draws it as a picture, with red boxes around anything hidden. Press **Reveal** and there's your message.

<p align="center"><img src="docs/gifs/cipher.gif" width="820" alt="A song drawn as a picture in Cipher, with four hidden copies boxed in red. Pressing Reveal shows the message"></p>

- Add a **passphrase** and only people who know it can read the message. Forget it and it's gone, nobody can get it back.
- It survives WAV, FLAC and 320k MP3. Most social media squashes songs too hard, so send the file itself.
- About 4 KB fits in a minute of music. That's a lot of text, but only very small files.

[How the hiding works](docs/hiding.md)

## Install

Pick your system. Each one is a single step and takes about a minute.

| you have | get it |
|---|---|
| **Linux** | [paste one line](#linux-any-distro) |
| **Windows** 10 / 11 | [Sono-windows-setup.exe](https://github.com/Fan-07/sono/releases/latest/download/Sono-windows-setup.exe) ([notes](#windows-10--11)) |
| **Mac** (macOS 11+) | [paste one line](#macos-11-or-newer) |
| **Android** 8+ | [Sono-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-android.apk) ([notes](#android-phone)) |

You get **Sono** in your app menu. Computers also get the [`sono` command](#the-terminal-version). These links always give you the newest version.

### Linux (any distro)

Paste this into a terminal and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

It works out which Linux you have and installs Sono the normal way for it. It may ask for your password. Needs a 64-bit PC (x86_64).

<details>
<summary>What it does on each Linux, and how to do it by hand</summary>

| you're on | what the command does | by hand, from the [releases page](https://github.com/Fan-07/sono/releases/latest) |
|---|---|---|
| **Arch**, Manjaro, EndeavourOS, CachyOS | installs the `sono-bin` package with pacman | download `sono-bin-x.y.z-1-x86_64.pkg.tar.zst`, then `sudo pacman -U` it |
| **Ubuntu**, Debian, Mint, Pop!_OS, Zorin | installs the `.deb` with apt | download `Sono_x.y.z_amd64.deb`, then `sudo apt install ./Sono_*_amd64.deb` |
| **Fedora**, openSUSE | installs the `.rpm` with dnf or zypper | download `Sono-x.y.z-1.x86_64.rpm`, then `sudo dnf install ./Sono-*.rpm` |
| **anything else** (Void, Alpine, NixOS, Gentoo…) | puts the AppImage in your home folder and adds Sono to your app menu, no password needed | download `Sono_x.y.z_amd64.AppImage`, `chmod +x` it and double-click |

On Arch you can also build the package yourself from a clone: `cd packaging/arch && makepkg -si`. It just repacks the release, so it takes seconds.

</details>

<details>
<summary>Install script options</summary>

Put them after `sh -s --`, like `curl -fsSL …/install.sh | sh -s -- --user`.

- `--user` (Linux) puts Sono in your home folder (AppImage) even when your system has a package manager, no password needed
- `--version v1.4.0` installs that version instead of the newest
- `--from Sono_1.4.0_universal.dmg` (macOS) installs from a .dmg you already downloaded

</details>

### Windows 10 / 11

Download **[Sono-windows-setup.exe](https://github.com/Fan-07/sono/releases/latest/download/Sono-windows-setup.exe)** and run it. No admin rights needed. Windows might show a blue "unknown publisher" box because the installer isn't code-signed (that costs money): click **More info**, then **Run anyway**.

### macOS 11 or newer

Open **Terminal** (press ⌘ Space, type `terminal`, press Enter), paste this and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

Sono lands in your Applications folder. No password, nothing to click through, and it works on every Mac, Apple Silicon or Intel.

<details>
<summary>Rather not use Terminal?</summary>

Download **[Sono-mac.dmg](https://github.com/Fan-07/sono/releases/latest/download/Sono-mac.dmg)**, open it and drag Sono into Applications. The first time you open it, macOS says it "can't check it for malicious software", because Sono isn't signed by Apple (that costs $99 a year). That's expected. To open it anyway:

1. Right-click (or Control-click) Sono in Applications and pick **Open**.
2. Click **Open** in the box that pops up.

On macOS 15 (Sequoia) and newer that box has no Open button. Click **Done**, then go to System Settings → Privacy & Security, scroll down to "Sono was blocked", and click **Open Anyway**. Or paste `xattr -dr com.apple.quarantine /Applications/Sono.app` into Terminal. You only do this once; after that it opens normally. (The Terminal line above skips all this.)

</details>

### Android phone

On your phone, open **[Sono-android.apk](https://github.com/Fan-07/sono/releases/latest/download/Sono-android.apk)**, tap the download, then **Install** (Android asks once to allow installs from your browser).

**Only want your own music?** **[Sono Offline](https://github.com/Fan-07/sono/releases/latest/download/Sono-Offline-android.apk)** is a separate app that opens straight on your library and can't go online at all. You can have both. [How it works](docs/offline-app.md).

### iPhone

Not yet, sorry. An iPhone app needs a paid Apple developer account to install anywhere but the builder's own phone.

### Updating

Sono tells you when there's a new version. Click **Update now**, on the little card or in Settings → Updates.

- **Linux and Mac:** it installs itself and offers to restart. `sono update` in a terminal does the same.
- **Windows:** the new installer opens, and you click through it.
- **Android:** your browser downloads it. Tap it, then **Update**.

### Uninstalling

**Linux and Mac:** paste this into a terminal.

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/uninstall.sh | sh
```

It asks once, then removes the app, the `sono` command, and Sono's settings and cache. It never touches your music. Put `-s -- --keep-data` after `sh` to keep your settings for later.

**Windows:** Settings → Apps → Sono → Uninstall, and tick "Delete the application data". The songs in your Music folder stay.

**Android:** press and hold Sono's icon → **Uninstall**. Tick **Keep app data** if you might come back: your songs, downloads and playlists are then still there when you install Sono again. Without the tick they go with it.

Installed Sono again? Songs still in `Music/Sono` are back in your library, marked as downloaded.

### How much space it takes

| | download | installed |
|---|---|---|
| **Linux** | about 11 MB | **about 26 MB** |
| Linux, as an AppImage | about 87 MB | the same (it carries its own copies of the libraries) |
| **Windows** | about 8 MB | |
| **Mac** | about 20 MB | **about 43 MB** (it holds an Apple Silicon and an Intel copy) |
| **Android** | about 19 MB | |

Your settings and library list add a few KB. Sono draws its window with your system's web view, which most computers already have. If a Linux doesn't, the installer adds it: about 177 MB on a bare Ubuntu 24.04.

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

## Build it yourself

Only for working on Sono's code. You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 20+, plus [a few system packages](docs/building.md).

```sh
git clone https://github.com/Fan-07/sono && cd sono/app
npm ci
npm run tauri dev
```

Making installers, how releases work and what's in each folder: [docs/building.md](docs/building.md).

Fonts are [Doto](https://fonts.google.com/specimen/Doto) and [Inter](https://rsms.me/inter/), both under the SIL Open Font License. Sono itself is MIT, so do whatever, just don't blame me.

<sub>Album covers and artist pictures belong to the people who made them. They're only here to show what Sono looks like, and none of them are connected to Sono.</sub>
