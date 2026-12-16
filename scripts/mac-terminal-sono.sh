#!/bin/sh
# Builds the `sono` terminal command for the Mac app to carry inside Sono.app
# (it ends up at Sono.app/Contents/MacOS/sono, and install.sh links it onto your PATH).
#
# Tauri runs this before it builds the Mac app (see app/src-tauri/tauri.macos.conf.json),
# and says which Mac it's building for in TAURI_ENV_TARGET_TRIPLE. "universal" means
# both kinds of Mac at once: Apple Silicon (M1 and newer) and the older Intel ones.
#
# The result always lands in target/mac-terminal/sono, wherever it was built.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/mac-terminal"
triple="${1:-${TAURI_ENV_TARGET_TRIPLE:-}}"

build() { cargo build --release --locked -p sono-cli --manifest-path "$root/Cargo.toml" "$@"; }

mkdir -p "$out"
case "$triple" in
  universal*)
    build --target aarch64-apple-darwin
    build --target x86_64-apple-darwin
    lipo -create -output "$out/sono" \
      "$root/target/aarch64-apple-darwin/release/sono" \
      "$root/target/x86_64-apple-darwin/release/sono"
    ;;
  "")
    build
    cp "$root/target/release/sono" "$out/sono"
    ;;
  *)
    build --target "$triple"
    cp "$root/target/$triple/release/sono" "$out/sono"
    ;;
esac

# Macs only run programs that carry a signature, even a homemade ("ad-hoc") one like this.
# Signing it here means the app's own signature can vouch for it too.
codesign --force --sign - "$out/sono"
echo "built $out/sono ($(lipo -archs "$out/sono"))"
