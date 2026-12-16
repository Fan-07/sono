**Linux:** paste this into a terminal. It picks the right package below for your system and installs it, along with anything it needs.

```sh
curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
```

Already have Sono? Run `sono update` instead.

**Windows:** download `Sono_…_x64-setup.exe` and run it. You get the Sono app, and its terminal version (the `sono` command; open a new terminal after installing).

Prefer to pick a file yourself? `.deb` for Ubuntu/Debian, `.pkg.tar.zst` for Arch (`sudo pacman -U` it), `.rpm` for Fedora/openSUSE, `.AppImage` for anything else. The `sono-terminal-only-…` archives hold just the `sono` command, without the app.

See the [README](https://github.com/Fan-07/sono#readme) for how to use it, and how to uninstall.
