"""Fetch the pinned MSIME dictionary or collect notices for the native Rust build."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
PINS = json.loads((ROOT / "source/pins.json").read_text())["msime"]
CACHE = (
    Path(
        os.environ.get("INKFLOW_BUILD_CACHE")
        or Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
        / "inkflow-build"
    )
    / "archives"
)


def archive(name, digest, url=None):
    local = ROOT / ".cache/archives" / name
    if local.is_file():
        verify(local, digest)
        return local
    cached = CACHE / name
    if not cached.is_file():
        url = (
            url
            or f"https://github.com/metasequoiaime/msime/releases/download/{PINS['release']}/{name}"
        )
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
            shutil.copytree(src, ROOT / "resources", dirs_exist_ok=True)
    model = PINS["model"]
    path = archive(model["name"], model["sha256"], model["url"])
    shutil.copy2(path, ROOT / "resources" / model["name"])


def notices(dest, target="x86_64-unknown-linux-gnu", windows=False):
    """Use the locked native dependency graph, not a prebuilt library's credits."""
    def packages(manifest, *features):
        graph = json.loads(subprocess.check_output([
            "cargo", "+1.99.1", "metadata", *features, "--format-version", "1",
            "--locked", "--offline", "--filter-platform", target,
            "--manifest-path", str(ROOT / manifest),
        ]))
        return {p["id"]: p for p in graph["packages"] if p["id"] not in graph["workspace_members"]}

    deps = packages("source/Cargo.toml")
    if windows:
        deps.update(packages("source/windows/Cargo.toml", "--features", "panel"))
    dest.mkdir(parents=True)
    index = []
    for package in deps.values():
        name, version = package["name"], package["version"]
        source = Path(package["manifest_path"]).parent
        url = (
            f"https://crates.io/crates/{name}/{version}"
            if package["source"]
            else "see source/pins.json"
        )
        index.append(f"{name} {version}   {package['license']}   {url}")
        folder = dest / f"{name}-{version}"
        for item in source.iterdir():
            if item.is_file() and item.name.lower().startswith(
                ("license", "copying", "notice", "copyright")
            ):
                folder.mkdir(exist_ok=True)
                shutil.copy2(item, folder / item.name)
        if name == "zhhz":
            shutil.copy2(source / "data/UPSTREAM", folder / "OpenCC-UPSTREAM.txt")
        if name == "msime-engine":
            shutil.copytree(source / "licenses", folder / "licenses")
            shutil.copy2(source / "README.md", folder)
    (dest / "SOURCE.txt").write_text(
        "InkFlow | Rust packages, licenses and corresponding source\n"
        "Unmodified upstream packages. Dictionary notices are in resources/.\n\n"
        f"Sentence model (Apache-2.0)   {PINS['model']['url']}\n\n"
        + "\n".join(sorted(index))
        + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--notices":
        notices(Path(sys.argv[2]))
    else:
        main()
