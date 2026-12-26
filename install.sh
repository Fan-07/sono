#!/bin/sh
# Installs Sono (the desktop app and the `sono` terminal command) on Linux and macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
#
# It downloads a ready-made package from the newest GitHub release, so nothing gets compiled.
# Linux: your package manager (pacman, apt, dnf, zypper) installs it along with the libraries
# it needs. On other distros it falls back to the AppImage, kept in your home folder (no sudo).
# macOS: Sono.app goes into Applications and `sono` onto your PATH. One app for every Mac.
#
# Run the same line again to update Sono. To remove it, use uninstall.sh.
#
# Options (after `sh -s --` when piping):
#   --user          Linux: skip the package manager, put the AppImage in your home folder
#   --version vX.Y.Z  install that release instead of the newest one (also: SONO_VERSION=vX.Y.Z)
#   --from FILE     macOS: install from a Sono .dmg you already have, instead of downloading
set -eu

REPO="Fan-07/sono"
GH="https://github.com/$REPO"

say()  { printf '\033[1msono:\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33msono:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31msono:\033[0m %s\n' "$*" >&2; exit 1; }
has()  { command -v "$1" >/dev/null 2>&1; }

USER_MODE=0
VERSION="${SONO_VERSION:-}"
FROM=""
while [ $# -gt 0 ]; do
  case "$1" in
    --user) USER_MODE=1 ;;
    --version) shift; VERSION="${1:-}" ;;
    --version=*) VERSION="${1#*=}" ;;
    --from) shift; FROM="${1:-}" ;;
    --from=*) FROM="${1#*=}" ;;
    -h|--help) sed -n '2,18p' "$0" 2>/dev/null || true; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

OS="$(uname -s)"
case "$OS" in
  Linux) [ "$(uname -m)" = x86_64 ] || die "Sono only has ready-made Linux builds for 64-bit Intel/AMD (x86_64) for now" ;;
  Darwin) ;; # the Mac app is universal: Apple Silicon and Intel both run it natively
  *) die "this script is for Linux and macOS. On Windows, run $GH/releases/latest/download/Sono-windows-setup.exe" ;;
esac
if [ -n "$FROM" ]; then
  [ "$OS" = Darwin ] || die "--from only works on macOS"
  [ -f "$FROM" ] || die "can't find $FROM"
fi

# --- downloading -------------------------------------------------------------------------
if has curl; then
  fetch()  { curl -fL --progress-bar -o "$2" "$1"; }
  exists() { curl -fsIL -o /dev/null "$1"; }
  latest() { curl -fsSLI -o /dev/null -w '%{url_effective}' "$GH/releases/latest"; }
elif has wget; then
  fetch()  { wget -q --show-progress -O "$2" "$1"; }
  exists() { wget -q --spider "$1"; }
  latest() { wget -S --spider "$GH/releases/latest" 2>&1 | sed -n 's/^ *[Ll]ocation: *//p' | tail -n1 | tr -d '\r'; }
else
  die "please install curl (or wget) first"
fi

if [ -n "$FROM" ] && [ -z "$VERSION" ]; then
  # a file already here: no need to ask GitHub. Sono_1.4.0_universal.dmg -> 1.4.0
  VERSION="$(basename "$FROM" | sed -n 's/^Sono_\([0-9][0-9.]*\)_.*/v\1/p')"
  VERSION="${VERSION:-v0}"
elif [ -z "$VERSION" ]; then
  VERSION="$(latest)" || die "couldn't reach GitHub to find the newest version"
  VERSION="${VERSION##*/}"
fi
case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
case "$VERSION" in v[0-9]*) ;; *) die "couldn't find the newest version (is GitHub reachable?)" ;; esac
VER="${VERSION#v}"
DL="$GH/releases/download/$VERSION"

TMP="$(mktemp -d)"
MNT=""   # macOS: where the .dmg is opened, so it gets closed again whatever happens
cleanup() {
  if [ -n "$MNT" ]; then hdiutil detach -quiet -force "$MNT" 2>/dev/null || true; fi
  rm -rf "$TMP"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

# --- root, only when the package manager needs it ----------------------------------------
if [ "$(id -u)" = 0 ]; then SUDO=""
elif has sudo; then SUDO="sudo"
elif has doas; then SUDO="doas"
else SUDO="none"
fi
need_root() {
  [ "$SUDO" != none ] && return 0
  warn "no sudo/doas here, so installing into your home folder instead"
  return 1
}

# --- the ways to install -----------------------------------------------------------------
install_pacman() {
  say "downloading Sono ${VER}…"
  # download it ourselves: given a link, pacman also wants a .sig signature file next to it,
  # which GitHub releases don't have. A downloaded file installs fine without one.
  pkg="sono-bin-$VER-1-x86_64.pkg.tar.zst"
  fetch "$DL/$pkg" "$TMP/$pkg"
  chmod 644 "$TMP/$pkg"
  chmod 755 "$TMP"
  say "installing with pacman (it grabs any missing libraries)…"
  # --needed: re-running on the same version does nothing
  $SUDO pacman -U --needed --noconfirm "$TMP/$pkg"
}

install_apt() {
  say "downloading Sono ${VER}…"
  fetch "$DL/Sono_${VER}_amd64.deb" "$TMP/Sono_${VER}_amd64.deb"
  chmod 644 "$TMP/Sono_${VER}_amd64.deb"
  say "installing with apt (it grabs any missing libraries)…"
  if ! $SUDO apt-get install -y "$TMP/Sono_${VER}_amd64.deb"; then
    say "refreshing the package list and trying once more…"
    $SUDO apt-get update
    $SUDO apt-get install -y "$TMP/Sono_${VER}_amd64.deb"
  fi
}

rpm_url() { echo "$DL/Sono-$VER-1.x86_64.rpm"; }

install_dnf() {
  say "installing Sono $VER with dnf (it grabs any missing libraries)…"
  $SUDO dnf install -y "$(rpm_url)"
}

install_zypper() {
  say "downloading Sono ${VER}…"
  fetch "$(rpm_url)" "$TMP/sono.rpm"
  say "installing with zypper (it grabs any missing libraries)…"
  $SUDO zypper --non-interactive install --allow-unsigned-rpm "$TMP/sono.rpm"
}

install_user() {
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  bin="$HOME/.local/bin"
  mkdir -p "$data/sono" "$bin" "$data/applications" "$data/icons/hicolor/512x512/apps"

  say "downloading Sono $VER (AppImage, about 85 MB)…"
  fetch "$DL/Sono_${VER}_amd64.AppImage" "$TMP/Sono.AppImage"
  fetch "$DL/sono-terminal-only-$VERSION-linux-x86_64.tar.gz" "$TMP/cli.tar.gz" 2>/dev/null ||
    fetch "$DL/sono-cli-$VERSION-linux-x86_64.tar.gz" "$TMP/cli.tar.gz"   # releases before 1.3 used this name
  fetch "https://raw.githubusercontent.com/$REPO/$VERSION/assets/icon.png" "$TMP/icon.png" || true

  install -m 755 "$TMP/Sono.AppImage" "$data/sono/Sono.AppImage"
  tar -xzf "$TMP/cli.tar.gz" -C "$TMP" sono
  install -m 755 "$TMP/sono" "$bin/sono"
  ln -sf "$data/sono/Sono.AppImage" "$bin/sono-desktop"
  [ -s "$TMP/icon.png" ] && install -m 644 "$TMP/icon.png" "$data/icons/hicolor/512x512/apps/sono-desktop.png"
  cat > "$data/applications/sono.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Sono
Comment=A music player that hides messages in sound
Exec=$data/sono/Sono.AppImage %F
Icon=sono-desktop
Categories=AudioVideo;Audio;Music;
StartupWMClass=sono-desktop
Terminal=false
EOF
  # what got installed and how, so uninstall.sh (and a future updater) know
  printf 'version=%s\nmethod=user\n' "$VER" > "$data/sono/installed"
  has update-desktop-database && update-desktop-database -q "$data/applications" 2>/dev/null || true

  case ":$PATH:" in *":$bin:"*) ;; *) warn "add ~/.local/bin to your PATH to use the \`sono\` command" ;; esac
  if ! { ldconfig -p 2>/dev/null | grep -q 'libfuse\.so\.2'; }; then
    warn "AppImages need FUSE 2 to start. If Sono doesn't open, install it (often called libfuse2 or fuse2)"
  fi
}

# --- macOS -------------------------------------------------------------------------------
# Sono.app goes where it already is (updating), else into /Applications, or into the
# Applications folder in your home if you can't write to that one. A Mac lets anyone in the
# "admin" group (the first account on every Mac) write to /Applications, so no password.
mac_app_dir() {
  for d in /Applications "$HOME/Applications"; do
    if [ -d "$d/Sono.app" ]; then echo "$d"; return; fi
  done
  if [ -w /Applications ]; then echo /Applications; else echo "$HOME/Applications"; fi
}

# A folder on your PATH that `sono` can go in: Homebrew's or /usr/local/bin when you can
# write there, else ~/.local/bin (and a note about adding it to PATH).
mac_bin_dir() {
  # updating: keep it where it is (Sono's own updater runs this with a short PATH)
  for d in /opt/homebrew/bin /usr/local/bin "$HOME/.local/bin"; do
    case "$(readlink "$d/sono" 2>/dev/null)" in */Sono.app/Contents/MacOS/sono) echo "$d"; return ;; esac
  done
  for d in /opt/homebrew/bin /usr/local/bin; do
    case ":$PATH:" in *":$d:"*) [ -d "$d" ] && [ -w "$d" ] && { echo "$d"; return; } ;; esac
  done
  echo "$HOME/.local/bin"
}

install_mac() {
  dmg="$TMP/Sono.dmg"
  if [ -n "$FROM" ]; then
    cp "$FROM" "$dmg"
  else
    say "downloading Sono $VER for Mac (about 20 MB)…"
    fetch "$DL/Sono_${VER}_universal.dmg" "$dmg" ||
      die "couldn't download Sono $VER for Mac (versions before 1.4 had none). Try without --version"
  fi

  say "opening the disk image…"
  MNT="$TMP/dmg"
  mkdir -p "$MNT"
  hdiutil attach -nobrowse -readonly -noautoopen -quiet -mountpoint "$MNT" "$dmg" ||
    { MNT=""; die "couldn't open the downloaded disk image (try running this again)"; }
  [ -d "$MNT/Sono.app" ] || die "the disk image doesn't have Sono.app in it"

  apps="$(mac_app_dir)"
  mkdir -p "$apps"
  say "putting Sono.app in ${apps}…"
  # copy next to the old one first, then swap: a failed copy leaves the old Sono working.
  # A Sono that's open keeps running the old version until it restarts.
  rm -rf "$apps/.Sono.app.new"
  ditto "$MNT/Sono.app" "$apps/.Sono.app.new"
  hdiutil detach -quiet "$MNT" 2>/dev/null || true
  MNT=""
  rm -rf "$apps/Sono.app"
  mv "$apps/.Sono.app.new" "$apps/Sono.app"
  # downloaded with curl, so macOS hasn't marked it "from the internet": it opens with no
  # "unidentified developer" warning. Clear the mark anyway in case a browser added one.
  xattr -dr com.apple.quarantine "$apps/Sono.app" 2>/dev/null || true

  cli="$apps/Sono.app/Contents/MacOS/sono"
  bin="$(mac_bin_dir)"
  if [ "$(readlink "$bin/sono" 2>/dev/null)" != "$cli" ]; then
    mkdir -p "$bin"
    ln -sf "$cli" "$bin/sono"
    fresh=1
  else
    fresh=0
  fi
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) [ "$fresh" = 1 ] && warn "add $bin to your PATH to use the \`sono\` command:  echo 'export PATH=\"$bin:\$PATH\"' >> ~/.zprofile" ;;
  esac

  # what got installed where, so uninstall.sh knows
  note="$HOME/Library/Application Support/sono-installer"
  mkdir -p "$note"
  printf 'version=%s\nmethod=mac\napp=%s\ncli=%s\n' "$VER" "$apps/Sono.app" "$bin/sono" > "$note/installed"

  say "done! Sono $VER is in $apps. Open it from Launchpad or Spotlight, or type \`sono\` in a terminal."
  say "to update later, run this same command again (or \`sono update\`)."
}

# --- pick one ----------------------------------------------------------------------------
if [ "$OS" = Darwin ]; then
  install_mac
  exit 0
fi

# updating a home-folder install? keep it in the home folder
if grep -qs '^method=user' "${XDG_DATA_HOME:-$HOME/.local/share}/sono/installed"; then USER_MODE=1; fi

if [ "$USER_MODE" = 1 ]; then
  install_user
elif has pacman && need_root; then
  install_pacman
elif has apt-get && has dpkg && need_root; then
  install_apt
elif { has dnf || has zypper; } && exists "$(rpm_url)" && need_root; then
  if has dnf; then install_dnf; else install_zypper; fi
else
  install_user
fi

say "done! Sono $VER is installed. Open it from your app menu, or type \`sono\` in a terminal."
say "to update later, run this same command again."
