"""Share pinned upstream trees, never edit an existing checkout."""

import argparse
import json
import os
import shutil
import tarfile
import tempfile
import urllib.request
from pathlib import Path

base = Path(__file__).resolve().parent
policy = json.loads((base / "pins.json").read_text(encoding="utf-8"))
flags = argparse.ArgumentParser()
flags.add_argument(
    "--archives",
    type=Path,
    help="existing GitHub archives named rune.tar.gz and psychoscript.tar.gz",
)
opts = flags.parse_args()
projects = ["psychoscript", "rune"]
archives = base.parent / ".cache/archives"
if opts.archives is None and all(
    (archives / f"{n}.tar.gz").is_file() for n in projects
):
    opts.archives = archives
for name in projects:
    rev = policy[name]
    if len(rev) != 40 or not all(c in "0123456789abcdef" for c in rev):
        raise ValueError("Invalid pinned revision")
# One immutable pair of dependency trees per pin set, shared by successive checkouts.
cache = Path(
    os.environ.get("INKFLOW_BUILD_CACHE")
    or (
        Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
        / "inkflow-build"
    )
).resolve()
sources = cache / "sources"
sources.mkdir(mode=0o700, parents=True, exist_ok=True)
key = policy["rune"] + "-" + policy["psychoscript"]
if os.name == "nt":
    import hashlib
    key = hashlib.sha256(key.encode()).hexdigest()[:20]
dest_root = sources / key
lock = (sources / ".prepare.lock").open("a")
if os.name == "nt":
    import msvcrt
    lock.seek(0)
    msvcrt.locking(lock.fileno(), msvcrt.LK_LOCK, 1)
else:
    import fcntl
    fcntl.flock(lock, fcntl.LOCK_EX)
for name in projects:
    local = base / name
    if local.is_symlink() or (os.name == "nt" and local.is_junction()):
        if local.resolve().parent.parent != sources:
            raise SystemExit(f"Unmanaged link: {local}")
    elif local.exists():
        raise SystemExit(
            f"Existing checkout at {local}. Move both local dependency trees aside or use INKFLOW_LOCAL_SOURCES=1."
        )
if not dest_root.exists():
    with tempfile.TemporaryDirectory(dir=sources) as tmp:
        tmp = Path(tmp)
        for name in projects:
            rev = policy[name]
            arc = (opts.archives or tmp) / (name + ".tar.gz")
            if not opts.archives:
                org = "anomalyco"
                url = f"https://codeload.github.com/{org}/{name}/tar.gz/{rev}"
                print("Fetching", url, flush=True)
                with (
                    urllib.request.urlopen(url, timeout=120) as r,
                    arc.open("wb") as out,
                ):
                    shutil.copyfileobj(r, out)
            dest = tmp / (name + "-extract")
            dest.mkdir()
            with tarfile.open(arc) as tar:
                if tar.pax_headers.get("comment") != rev:
                    raise ValueError("Unexpected GitHub commit id for " + name)
                tar.extractall(dest, filter="data")
            (checkout,) = dest.iterdir()
            checkout.rename(tmp / name)
        # Keep Rust sources untouched. Use the exact PsychoScript checkout instead of a Cargo Git fetch.
        manifest = tmp / "rune/Cargo.toml"
        content = manifest.read_text(encoding="utf-8")
        (line,) = [
            v for v in content.splitlines() if v.startswith("psychoscript = { git = ")
        ]
        if policy["psychoscript"] not in line:
            raise ValueError("Dependency pin mismatch")
        manifest.write_text(
            content.replace(
                line,
                'psychoscript = { path = "../psychoscript/rust/crates/psychoscript", default-features = false }',
            ), encoding="utf-8"
        )
        staged = tmp / "ready"
        staged.mkdir()
        for name in projects:
            (tmp / name).rename(staged / name)
        staged.rename(dest_root)
for name in projects:
    local = base / name
    target = dest_root / name
    if not (
        target / "Cargo.toml"
        if name == "rune"
        else target / "rust/crates/psychoscript/Cargo.toml"
    ).is_file():
        raise SystemExit(f"Incomplete source cache: {target}")
    if os.name == "nt":
        # NTFS directory junctions work without developer mode or elevation.
        import _winapi
        if local.is_junction() and local.resolve() != target:
            local.rmdir()
        if not local.is_junction():
            _winapi.CreateJunction(str(target), str(local))
    elif not local.is_symlink() or local.readlink() != target:
        with tempfile.TemporaryDirectory(dir=base) as staging:
            link = Path(staging) / name
            link.symlink_to(target, target_is_directory=True)
            link.replace(local)
