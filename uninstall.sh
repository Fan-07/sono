#!/bin/sh
# Removes every trace of the installed Sono app from this computer (Linux and macOS):
# the app, the `sono` command, its menu entry and icon, and its saved settings,
# library list and cache. Your music files and the source code folder are never touched.
#
#   curl -fsSL https://raw.githubusercontent.com/fa-wn/sono/main/uninstall.sh | sh
#
# Options (after `sh -s --` when piping):
#   -y, --yes     don't ask before removing
#   --keep-data   keep settings and library list (handy if you plan to reinstall)
set -eu

say()  { printf '\033[1msono:\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33msono:\033[0m %s\n' "$*" >&2; }
has()  { command -v "$1" >/dev/null 2>&1; }

YES=0
KEEP_DATA=0
for arg in "$@"; do
  case "$arg" in
    -y|--yes) YES=1 ;;
    --keep-data) KEEP_DATA=1 ;;
    -h|--help) sed -n '2,11p' "$0" 2>/dev/null || true; exit 0 ;;
    *) warn "unknown option: $arg"; exit 1 ;;
  esac
done

# asks before going ahead (on the terminal, even when this script is piped in through curl)
confirm() {
  say "this will remove:$found"
  say "your music files and any Sono source folder stay where they are."
  [ "$YES" = 1 ] && return 0
  if (exec </dev/tty) 2>/dev/null; then
    printf 'sono: go ahead? [Y/n] ' >/dev/tty
    read -r answer </dev/tty || answer=""
    case "$answer" in [Nn]*) say "nothing removed."; exit 0 ;; esac
  fi
}

found=""
add() { found="$found
  - $*"; }
APP_ID="io.github.fan07.sono"

# --- macOS -------------------------------------------------------------------------------
if [ "$(uname -s)" = Darwin ]; then
  NOTE="$HOME/Library/Application Support/sono-installer"
  APPS=""
  for a in /Applications/Sono.app "$HOME/Applications/Sono.app"; do
    if [ -d "$a" ]; then APPS="$APPS
$a"; add "$a"; fi
  done
  # the `sono` command: only links that point into a Sono.app are ours
  LINKS=""
  for l in /opt/homebrew/bin/sono /usr/local/bin/sono "$HOME/.local/bin/sono"; do
    case "$(readlink "$l" 2>/dev/null)" in */Sono.app/Contents/MacOS/sono) LINKS="$LINKS
$l"; add "the \`sono\` command ($l)" ;; esac
  done
  DATA_DIRS=""
  if [ "$KEEP_DATA" = 0 ]; then
    L="$HOME/Library"
    for d in "$L/Application Support/$APP_ID" "$L/Caches/$APP_ID" "$L/WebKit/$APP_ID" \
             "$L/HTTPStorages/$APP_ID" "$L/Logs/$APP_ID" "$L/Saved Application State/$APP_ID.savedState" \
             "$L/Preferences/$APP_ID.plist"; do
      [ -e "$d" ] && DATA_DIRS="$DATA_DIRS
$d"
    done
    [ -n "$DATA_DIRS" ] && add "Sono's settings, library list and cache (in ~/Library)"
  fi
  [ -d "$NOTE" ] && DATA_DIRS="$DATA_DIRS
$NOTE"

  if [ -z "$found" ]; then
    say "Sono isn't installed here, nothing to remove."
    exit 0
  fi
  confirm
  osascript -e 'quit app "Sono"' >/dev/null 2>&1 || true
  # one path per line: the names have spaces in them
  echo "$APPS
$LINKS
$DATA_DIRS" | while IFS= read -r f; do
    [ -n "$f" ] || continue
    if ! rm -rf "$f" 2>/dev/null; then
      say "$f needs your password to remove"
      sudo rm -rf "$f"
    fi
  done
  say "Sono is gone."
  exit 0
fi

# --- Linux -------------------------------------------------------------------------------
if [ "$(id -u)" = 0 ]; then SUDO=""
elif has sudo; then SUDO="sudo"
elif has doas; then SUDO="doas"
else SUDO=""
fi

DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"

# --- find what's installed ---------------------------------------------------------------

PKG=""
if has pacman && pacman -Q sono-bin >/dev/null 2>&1; then
  PKG="pacman"; add "the Sono package (pacman: sono-bin), plus libraries only it needed"
elif has dpkg-query && case "$(dpkg-query -W -f='${Status} ${Maintainer}' sono 2>/dev/null)" in "install ok installed fa-wn"|"install ok installed Fan-07") true ;; *) false ;; esac; then
  PKG="apt"; add "the Sono package (apt: sono)"
elif has rpm; then
  for name in sono Sono; do
    if rpm -q "$name" >/dev/null 2>&1 && rpm -q --qf '%{URL}%{VENDOR}%{SUMMARY}' "$name" 2>/dev/null | grep -qi 'sono\|hides messages'; then
      PKG="rpm:$name"; add "the Sono package (rpm: $name), plus libraries only it needed"; break
    fi
  done
fi

USER_FILES=""
for f in "$DATA/sono" "$HOME/.local/bin/sono-desktop" "$DATA/applications/sono.desktop" \
         "$DATA/icons/hicolor/512x512/apps/sono-desktop.png"; do
  if [ -e "$f" ] || [ -L "$f" ]; then USER_FILES="$USER_FILES $f"; fi
done
# ~/.local/bin/sono is ours only if the user install put it there
if [ -f "$DATA/sono/installed" ] && [ -e "$HOME/.local/bin/sono" ]; then
  USER_FILES="$USER_FILES $HOME/.local/bin/sono"
fi
[ -n "$USER_FILES" ] && add "the AppImage install in your home folder"

CARGO=0
if has cargo && cargo install --list 2>/dev/null | grep -q '^sono-cli '; then
  CARGO=1; add "the \`sono\` command built with \`cargo install\` (in ~/.cargo/bin)"
fi

DATA_DIRS=""
if [ "$KEEP_DATA" = 0 ]; then
  for d in "$DATA/$APP_ID" "$CONFIG/$APP_ID" "$CACHE/$APP_ID"; do
    [ -e "$d" ] && DATA_DIRS="$DATA_DIRS $d"
  done
  # shellcheck disable=SC2086
  [ -n "$DATA_DIRS" ] && add "Sono's settings, library list and cache ($(du -shc $DATA_DIRS 2>/dev/null | tail -n1 | cut -f1))"
fi

if [ -z "$found" ]; then
  say "Sono isn't installed here, nothing to remove."
  exit 0
fi

confirm

# --- remove ------------------------------------------------------------------------------
case "$PKG" in
  pacman) $SUDO pacman -Rns --noconfirm sono-bin ;;
  apt)    $SUDO apt-get purge -y sono ;;
  rpm:*)
    name="${PKG#rpm:}"
    if has dnf; then $SUDO dnf remove -y "$name"
    elif has zypper; then $SUDO zypper --non-interactive remove --clean-deps "$name"
    else $SUDO rpm -e "$name"
    fi ;;
esac

if [ "$CARGO" = 1 ]; then cargo uninstall sono-cli; fi

# shellcheck disable=SC2086 # the lists are space-separated paths we built above
[ -n "$USER_FILES" ] && rm -rf $USER_FILES
# shellcheck disable=SC2086
[ -n "$DATA_DIRS" ] && rm -rf $DATA_DIRS
has update-desktop-database && update-desktop-database -q "$DATA/applications" 2>/dev/null || true

say "Sono is gone."
if [ "$PKG" = apt ]; then
  say "apt may have kept libraries that only Sono used. \`sudo apt autoremove\` clears them (it also clears any other unused ones)."
fi
