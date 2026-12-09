#!/usr/bin/env python3
"""Cut a release: python3 scripts/release.py 0.2.0

Sets the version in the app's config and Cargo files, commits "release: v0.2.0"
and tags v0.2.0. It does not push: run `git push origin main v0.2.0` after a look.
CI then builds signed installers and stages them in Blob; the Publish workflow makes
them live on tallylight.dev (see docs/RELEASING.md).
"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONF = "app/src-tauri/tauri.conf.json"
CARGO = "app/src-tauri/Cargo.toml"
LOCK = "Cargo.lock"


def check_version(v: str) -> None:
    """Plain X.Y.Z only (the updater compares these)."""
    if not re.fullmatch(r"\d+\.\d+\.\d+", v or ""):
        sys.exit(f"Version must look like 1.2.3, got {v!r}")


def require_clean(porcelain: str) -> None:
    """Refuse to release with uncommitted changes (they'd be left out of the tag)."""
    if porcelain.strip():
        sys.exit("Commit or stash your changes first:\n" + porcelain)


def set_version(root: pathlib.Path, v: str) -> None:
    conf_path = root / CONF
    conf = json.loads(conf_path.read_text(encoding="utf-8"))
    conf["version"] = v
    conf_path.write_text(json.dumps(conf, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    cargo_path = root / CARGO
    cargo = cargo_path.read_text(encoding="utf-8")
    cargo, n = re.subn(r'(?m)^version = "[^"]*"$', f'version = "{v}"', cargo, count=1)
    if n != 1:
        sys.exit(f"No version line in {CARGO}")
    cargo_path.write_text(cargo, encoding="utf-8")

    lock_path = root / LOCK
    lock = lock_path.read_text(encoding="utf-8")
    lock, n = re.subn(r'(name = "aitl-app"\nversion = )"[^"]*"', rf'\g<1>"{v}"', lock, count=1)
    if n != 1:
        sys.exit(f"No aitl-app entry in {LOCK}")
    lock_path.write_text(lock, encoding="utf-8")


def current_version(root: pathlib.Path) -> str:
    return json.loads((root / CONF).read_text(encoding="utf-8"))["version"]


def git(*args: str) -> str:
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"git {' '.join(args)} failed:\n{r.stderr or r.stdout}")
    return r.stdout


def main(argv: list) -> None:
    if len(argv) != 2:
        sys.exit(__doc__)
    v = argv[1]
    check_version(v)
    require_clean(git("status", "--porcelain"))
    if current_version(ROOT) != v:  # first release: 0.1.0 is already set
        set_version(ROOT, v)
        git("commit", "-am", f"release: v{v}")
    git("tag", "-a", f"v{v}", "-m", f"Tally Light v{v}")
    print(f"Tagged v{v}. Push with: git push origin main v{v}")


if __name__ == "__main__":
    main(sys.argv)
