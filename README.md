<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">Sono</h1>

<p align="center">a music player that can also hide secret messages inside songs.<br>you can't really hear them, but they show up when you look at the song's spectrogram.</p>

<p align="center"><img src="docs/listen.png" width="820" alt="Sono playing a song, with a dot-matrix visualizer"></p>

Sono started as a normal music player: library, albums, queue, and a dot-matrix visualizer that's honestly the main character. Then it got a second job. Type a message (or pick a file), choose a song, and Sono tucks it into the music as tiny tones way up high where your ears barely care. Lock it with a passphrase if you want, and send the song to someone.

On their end, Sono draws the song as a picture (time going right, pitch going up, loudness as brightness) and puts dotted red boxes around anything hidden. Click reveal, type the passphrase, and the message comes back. It works on Windows and Linux, as a desktop app or a terminal command.

## Get it

Grab the latest from the [releases page](https://github.com/Fan-07/sono/releases/latest).

| you're on | download | then |
|---|---|---|
| Windows 10/11 | `Sono_x.y.z_x64-setup.exe` | run it. you get the app and the `sono` command (open a fresh terminal) |
| Ubuntu, Debian, Mint, Pop!_OS | `Sono_x.y.z_amd64.deb` | `sudo apt install ./Sono_*_amd64.deb`. app + `sono` command |
| Arch, Manjaro, EndeavourOS | `sono-bin-x.y.z-1-x86_64.pkg.tar.zst` | `sudo pacman -U` + the file (or paste its link straight in). pacman grabs the libraries. app + `sono` command |
| any other Linux | `Sono_x.y.z_amd64.AppImage` | `chmod +x` it and double-click. grab `sono-cli-…-linux-x86_64.tar.gz` too if you want the command |
| just the terminal | `sono-cli-…` zip / tar.gz | put `sono` (or `sono.exe`) somewhere on your PATH |

On Arch you can also build the package yourself from a clone: `cd packaging/arch && makepkg -si`. it doesn't compile anything, it just repacks the release, so it takes seconds.

Windows might show a blue "unknown publisher" box because the installer isn't code-signed (that costs money). Click "More info" and then "Run anyway".

## The app

Four places, all in the rail on the left. Nothing important is hidden in menus.

| screen | what happens there |
|---|---|
| **Listen** | what's playing, the visualizer, the wiggly progress bar, Up next. drop files anywhere to play them |
| **Library** | add a music folder once and Sono sorts it into albums (it only reads, nothing gets moved). right-click a song for **Play next** / **Add to queue** |
| **Cipher** | **Hide**: pick a song, write a message, save. **Reveal**: open a song and see what's in it |
| **Settings** | light / dark / follow the system, your music folders, whether `sono` is installed |

<p align="center"><img src="docs/cipher.png" width="820" alt="The Cipher screen: a spectrogram with four hidden copies outlined in red, and the revealed message"></p>

Media keys work, and Sono shows up in your system's media controls (GNOME, KDE, waybar, `playerctl`, the Windows volume flyout). Close it and it reopens on the same song, same spot, paused. And if a song you're playing has a message hidden in it, a little red dot shows up saying so. click it to go read it.

The graph in Cipher is fully poke-able. Scroll to zoom, drag to move around, hover for exact time/pitch/loudness, click a red box to zoom into it, and double-click to see the whole song again. Flip to **Log** if you want the low end spread out like a piano.

## The terminal version

Same engine, no window. `sono` on its own (or with files) is a full-screen player with the same dot-matrix look.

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

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 20+. On Linux you also need the WebKit and ALSA dev packages (`sudo apt install libwebkit2gtk-4.1-dev libasound2-dev librsvg2-dev`, or `webkit2gtk-4.1 alsa-lib` on Arch). On Windows you need the "Desktop development with C++" part of Visual Studio Build Tools.

```sh
git clone https://github.com/Fan-07/sono && cd sono
cargo install --path crates/sono-cli          # just the `sono` command
cd app && npm ci && npm run tauri build       # the app + installers, in target/release/bundle
npm run tauri dev                             # or run it with live reload while hacking
```

| folder | what's in it |
|---|---|
| `crates/sono-core` | the engine: decoding, playback, library, spectrograms, the hiding |
| `crates/sono-cli` | the `sono` command |
| `app/src-tauri` | the desktop app's Rust side |
| `app/src` | the interface (Svelte). `app/dev/mock.html` runs it in a browser with a fake backend |
| `packaging/arch` | the PKGBUILD behind the Arch package |

On Windows, add `-- --config src-tauri/bundle-windows.conf.json` to the build command if you want the installer to carry the `sono` command too. `cargo test --workspace` runs the tests, and one of them really does push a message through an MP3 encoder (needs `ffmpeg`).

Fonts are [Doto](https://fonts.google.com/specimen/Doto) and [Inter](https://rsms.me/inter/), both under the SIL Open Font License. Sono itself is MIT, so do whatever, just don't blame me.
