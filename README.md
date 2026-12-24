# Sono Offline: the source files

Everything Sono Offline is made of, so you can change it and build your own version. It's an Android music player that plays the songs already on your phone and never goes online.

On the phone the app is simply called **Sono**. "Sono Offline" is the name of this version of it, to tell it apart from regular Sono, which can go online.

These are the files of version **1.4.15**. They come from [github.com/Fan-07/sono](https://github.com/Fan-07/sono) and are under the [MIT license](LICENSE): use them, change them and share your version, as long as the `LICENSE` file stays in.

What the app does: [docs/offline-app.md](docs/offline-app.md).

## The easy way: let GitHub build it

Nothing to install except a way to upload the files.

1. Make a free [GitHub](https://github.com) account and install [GitHub Desktop](https://desktop.github.com).
2. In GitHub Desktop: **File → Add local repository**, pick this folder, choose **create a repository** when it offers, then **Publish repository**.
3. On your repository's page on GitHub, open **Actions → Build the app** and wait for the green tick.
4. Open that run, scroll down to **Artifacts** and download **Sono-Offline-android**. Unzip it, put the `.apk` on your phone and tap it to install.

Every time you change something and push it, GitHub builds a new one.

(Upload with GitHub Desktop or `git`, not by dragging files into the website: that has a 100 file limit.)

## Building it on your own computer

You need:

- [Node.js](https://nodejs.org) 22 or newer
- [Rust](https://rustup.rs), then run `rustup target add aarch64-linux-android`
- Java 21
- [Android Studio](https://developer.android.com/studio). In its SDK Manager, install the newest **Android SDK Platform**, **SDK Build-Tools**, **SDK Command-line Tools** and **NDK (Side by side)**
- on Windows: the [C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), and **Developer Mode** switched on in Windows settings

Tell the build where Android's tools are, with the NDK version you have.

Linux:

```sh
export ANDROID_HOME=~/Android/Sdk
export NDK_HOME=$ANDROID_HOME/ndk/<version>
```

Mac:

```sh
export ANDROID_HOME=~/Library/Android/sdk
export NDK_HOME=$ANDROID_HOME/ndk/<version>
```

Windows (PowerShell):

```powershell
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:NDK_HOME = "$env:ANDROID_HOME\ndk\<version>"
```

Then, from this folder:

```sh
cd app
npm ci
npm run offline-apk
```

The first build takes a while. The `.apk` ends up in `app/src-tauri/gen/android/app/build/outputs/apk`.

| command (in `app`) | what it does |
|---|---|
| `npm run offline-preview` | shows the screens in your browser with made-up songs; open `http://localhost:1420/dev/mock.html?screen=library`. Needs only Node.js |
| `npm run offline-phone` | runs it on a plugged-in phone and updates as you edit |
| `npm run offline-apk` | makes the `.apk` |
| `npm test` | the quick checks |

## Making it yours

Change the app id first. It's how Android tells apps apart, and with the original one yours can't be installed next to the original.

| to change | edit |
|---|---|
| **the app id** | the `applicationId` line in `app/src-tauri/gen/android/app/build.gradle.kts` (change `io.github.fan07.sono.offline`, leave `namespace` alone) |
| the name under the icon | `app/src-tauri/gen/android/app/src/offline/res/values/strings.xml` |
| the name inside the app | search for `Sono` in `app/src` and `app/src-tauri/src`; it's written into the texts. The About line is at the bottom of `app/src/views/Settings.svelte` |
| the icon | the `ic_launcher` pictures in `app/src-tauri/gen/android/app/src/main/res/mipmap-*`, and the background colour in `app/src-tauri/gen/android/app/src/main/res/values/ic_launcher_background.xml` |
| the "Get the newest" link and the address in About | `app/src/views/Settings.svelte` (they point at the original Sono) |
| the version number | `version` in `Cargo.toml`, `app/package.json` and `app/src-tauri/tauri.conf.json`. Raise it for every update |

Leave the other `io.github.fan07.sono` names as they are. The code uses them to find its own parts, and nobody sees them.

## Where things are

| folder | what's in it |
|---|---|
| `app/src/views` | the screens (Library, Listen, Playlists, Settings…) |
| `app/src/lib` | the pieces they're made of, plus colours and layout |
| `app/src-tauri/src` | connects the screens to the engine; `phone_music.rs` finds and edits the phone's songs |
| `app/src-tauri/gen/android` | the Android project; `app/src/offline` is what only Sono Offline has |
| `crates/sono-core` | the engine: playing, reading and editing songs, the library |
| `crates/sono-cli` | the terminal version of regular Sono; the phone app doesn't use it |

Regular Sono and Sono Offline are the same code. A setting called `TAURI_SONO_OFFLINE` picks which one gets built, and the `offline-…` commands switch it on for you. That's why there's code for online features in here: Sono Offline leaves it switched off, and Android blocks the internet for it anyway.

## Your own signing key

Android installs an update over the old version only if both were signed with the same key. Without a key of your own, builds use a throwaway test key. That's fine for trying things, but GitHub makes a new test key on every run, so you'd have to uninstall the old app before each update, and its playlists and settings would go with it.

If you'll update your version or give it to others, make a key once (`keytool` comes with Java):

```sh
keytool -genkeypair -v -keystore my-key.jks -alias mykey -keyalg RSA -keysize 4096 -validity 10000
```

**Back it up, and never share it or put it in the repository.** Use the same password for the key and the file if it asks twice.

- **GitHub builds:** in your repository, **Settings → Secrets and variables → Actions**, add `ANDROID_KEYSTORE` (the key file as base64 text: `base64 -w0 my-key.jks` on Linux, `base64 -i my-key.jks` on Mac), `ANDROID_KEY_PASSWORD` and `ANDROID_KEY_ALIAS` (`mykey`).
- **Your own computer:** make a file `app/src-tauri/gen/android/keystore.properties` with these three lines:

  ```
  storeFile=/full/path/to/my-key.jks
  password=your password
  keyAlias=mykey
  ```

The original's key isn't in here, so your version can't replace the original app on someone's phone. It installs as its own app once you've changed the app id.
