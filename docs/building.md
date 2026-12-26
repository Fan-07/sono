# Build Sono yourself

This part is for working on Sono's code. To just use Sono, the install command in the [README](../README.md#install) is much quicker: building from source compiles a few hundred libraries, takes 5+ minutes, and leaves several GB in `target/` (`cargo clean` frees it).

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
| `app/src-tauri/gen/android` | the Android project around it ([docs/phone.md](phone.md) has how to build it) |
| `app/src` | the interface (Svelte). `app/dev/mock.html` runs it in a browser with a fake backend |
| `packaging/arch` | the PKGBUILD behind the Arch package |
| `install.sh`, `uninstall.sh` | the one-line Linux installer and uninstaller |

On Windows, add `-- --config src-tauri/bundle-windows.conf.json` to the build command if you want the installer to carry the `sono` command too. `cargo test --workspace` runs the tests, and one of them really does push a message through an MP3 encoder (needs `ffmpeg`).
