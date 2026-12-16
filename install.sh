#!/bin/sh
# Installs Sono (the desktop app and the `sono` terminal command) on Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/Fan-07/sono/main/install.sh | sh
#
# It downloads a ready-made package from the newest GitHub release, so nothing gets compiled.
# Your package manager (pacman, apt, dnf, zypper) installs it along with the libraries it needs.
# On other distros it falls back to the AppImage, kept in your home folder (no sudo needed).
#
# Run the same line again to update Sono. To remove it, use uninstall.sh.
#
# Options (after `sh -s --` when piping):
#   --user          skip the package manager: put the AppImage in your home folder, no sudo
#   --version vX.Y.Z  install that release instead of the newest one (also: SONO_VERSION=vX.Y.Z)
set -eu

REPO="Fan-07/sono"
GH="https://github.com/$REPO"

say()  { printf '\033[1msono:\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33msono:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31msono:\033[0m %s\n' "$*" >&2; exit 1; }
has()  { command -v "$1" >/dev/null 2>&1; }

USER_MODE=0
VERSION="${SONO_VERSION:-}"
while [ $# -gt 0 ]; do
  case "$1" in
    --user) USER_MODE=1 ;;
    --version) shift; VERSION="${1:-}" ;;
    --version=*) VERSION="${1#*=}" ;;
    -h|--help) sed -n '2,16p' "$0" 2>/dev/null || true; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

[ "$(uname -s)" = Linux ] || die "this script is for Linux. On Windows, run Sono_…_x64-setup.exe from $GH/releases/latest"
[ "$(uname -m)" = x86_64 ] || die "Sono only has ready-made builds for 64-bit Intel/AMD (x86_64) for now"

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

if [ -z "$VERSION" ]; then
  VERSION="$(latest)" || die "couldn't reach GitHub to find the newest version"
  VERSION="${VERSION##*/}"
fi
case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
case "$VERSION" in v[0-9]*) ;; *) die "couldn't find the newest version (is GitHub reachable?)" ;; esac
VER="${VERSION#v}"
DL="$GH/releases/download/$VERSION"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT INT TERM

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
  say "downloading Sono $VER…"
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
  say "downloading Sono $VER…"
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
  say "downloading Sono $VER…"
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

# --- pick one ----------------------------------------------------------------------------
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
