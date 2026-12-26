**Linux and macOS:** paste this into a terminal. On Linux it picks the right package below for your system and installs it, along with anything it needs. On a Mac it puts Sono in Applications (one app for Apple Silicon and Intel Macs).

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

Already have Sono? Run `sono update` instead.

**macOS, without a terminal:** download `Sono-mac.dmg`, open it and drag Sono into Applications. The first time, right-click Sono and pick **Open** (it isn't signed by Apple, which costs money), then **Open** again. After that it opens normally.

**Windows:** download `Sono-windows-setup.exe` and run it. You get the Sono app, and its terminal version (the `sono` command; open a new terminal after installing).

**Android (8 or newer):** download `Sono-android.apk` and install it. Only want your own local files with no internet permission at all? Download `Sono-Offline-android.apk` instead (you can install both).

Prefer to pick a file yourself? `.deb` for Ubuntu/Debian, `.pkg.tar.zst` for Arch (`sudo pacman -U` it), `.rpm` for Fedora/openSUSE, `.AppImage` for anything else. The `sono-terminal-only-…` archives hold just the `sono` command, without the app.

See the [README](https://github.com/Fan-07/sono#readme) for how to use it, and how to uninstall.
