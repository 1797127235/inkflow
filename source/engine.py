"""Fetch the pinned, unmodified MSIME runtime and dictionary for Linux x86_64."""

import hashlib
import json
from pathlib import Path
import shutil
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
PINS = json.loads((ROOT / "source/pins.json").read_text())["msime"]
CACHE = ROOT / ".cache/archives"


def archive(name, digest):
    cached = CACHE / name
    if not cached.is_file():
        url = f"https://github.com/metasequoiaime/msime/releases/download/{PINS['release']}/{name}"
        print("Fetching", url, flush=True)
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            staging = Path(tmp) / name
            with (
                urllib.request.urlopen(url, timeout=180) as stream,
                staging.open("wb") as out,
            ):
                shutil.copyfileobj(stream, out)
            verify(staging, digest)
            staging.replace(cached)
    else:
        verify(cached, digest)
    return cached


def verify(path, digest):
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
            raise SystemExit(f"SHA-256 mismatch for {path}")


def main():
    CACHE.mkdir(parents=True, exist_ok=True)
    for name, digest in PINS["archives"].items():
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            with tarfile.open(archive(name, digest)) as tar:
                tar.extractall(tmp, filter="data")
            src = Path(tmp) / name.removesuffix(".tar.gz")
            if name.startswith("msime-engine-data-"):
                shutil.copytree(src, ROOT / "resources", dirs_exist_ok=True)
                continue
            for part in ("lib/libmsime_engine.so.1", "include/msime_engine.h"):
                dest = (
                    ROOT / part if part.startswith("lib/") else ROOT / "source" / part
                )
                dest.parent.mkdir(exist_ok=True)
                shutil.copy2(src / part, dest)
            notices = ROOT / "licenses"
            for file in (
                "LICENSE",
                "SOURCE.txt",
                "THIRD_PARTY_NOTICES.txt",
                "README.md",
            ):
                shutil.copy2(src / file, notices)
            shutil.copytree(src / "licenses", notices / "licenses", dirs_exist_ok=True)


if __name__ == "__main__":
    main()
