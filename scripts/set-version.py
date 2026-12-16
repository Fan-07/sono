#!/usr/bin/env python3
"""Sets Sono's version everywhere it's written down: python3 scripts/set-version.py 1.3.1

The release workflow runs this for every automatic release; you can run it by hand too.
"""
import json
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
ver = sys.argv[1].removeprefix("v") if len(sys.argv) == 2 else ""
if not re.fullmatch(r"\d+\.\d+\.\d+", ver):
    sys.exit("usage: set-version.py X.Y.Z")


def sub(path: str, pattern: str, repl: str, count: int = 1) -> None:
    p = root / path
    text, n = re.subn(pattern, repl, p.read_text(), count=count, flags=re.M)
    if n == 0:
        sys.exit(f"couldn't find the version in {path}")
    p.write_text(text)


# the workspace version, which every crate inherits
sub("Cargo.toml", r'^version = "[^"]*"', f'version = "{ver}"')
# the lock file's copies for our own three crates
for crate in ("sono-core", "sono-cli", "sono-app"):
    sub("Cargo.lock", rf'(^name = "{crate}"\nversion = )"[^"]*"', rf'\g<1>"{ver}"')
sub("app/src-tauri/tauri.conf.json", r'^  "version": "[^"]*"', f'  "version": "{ver}"')
sub("app/package.json", r'^  "version": "[^"]*"', f'  "version": "{ver}"')

lock_path = root / "app/package-lock.json"
lock = json.loads(lock_path.read_text())
lock["version"] = ver
lock["packages"][""]["version"] = ver
lock_path.write_text(json.dumps(lock, indent=2) + "\n")

print(f"version is now {ver}")
