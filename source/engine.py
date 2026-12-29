"""Prepare pinned Rime and offline voice resources or collect Rust notices."""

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

from build_paths import CACHE as BUILD_CACHE, LOCAL_ARCHIVES, PINS as BUILD, ROOT
from rime.prepare import prepare

PINS = BUILD["rime"]
CACHE = BUILD_CACHE / "archives"


def archive(name, digest, url):
    local = LOCAL_ARCHIVES / name
    if local.is_file():
        verify(local, digest)
        return local
    cached = CACHE / name
    if not cached.is_file():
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


def prepare_voice(platform):
    """Stage only the CPU C API, model files and redistributable notices."""
    CACHE.mkdir(parents=True, exist_ok=True)
    spec = BUILD["voice"]
    build = ROOT / "source/build/voice" / platform
    model = ROOT / "resources/voice"
    notices = ROOT / "resources/licenses/voice"
    for path in (build, model, notices):
        path.mkdir(parents=True, exist_ok=True)
    vocab = ROOT / "source/voice/bpe.vocab"
    verify(vocab, spec["vocab_sha256"])
    shutil.copyfile(vocab, model / "bpe.vocab")
    for name, (path, sha) in spec["files"].items():
        src = archive("voice-" + name, sha, "https://raw.githubusercontent.com/" + path)
        folder = build if name == "c-api.h" else notices
        shutil.copyfile(src, folder / name)
    shutil.copyfile(ROOT / "source/voice/README.md", notices / "README.md")
    shutil.copyfile(notices / "sherpa-LICENSE", notices / "X-ASR-Apache-2.0.txt")
    release = "https://github.com/k2-fsa/sherpa-onnx/releases/download"
    target, digest = spec["runtime"][platform]
    version = "v" + spec["sherpa"]
    runtime = f"sherpa-onnx-{version}-{target}-no-tts-lib.tar.bz2"
    libs = (["sherpa-onnx-c-api.dll", "sherpa-onnx-c-api.lib", "onnxruntime.dll",
             "onnxruntime_providers_shared.dll"] if platform == "windows"
            else ["libsherpa-onnx-c-api.so", "libonnxruntime.so"])
    for tag, name, sha, folder, prefix, files in [
        (version, runtime, digest, build, "lib/", libs),
        ("asr-models", spec["model"], spec["sha256"], model, "",
         ["encoder.int8.onnx", "decoder.onnx", "joiner.int8.onnx", "tokens.txt"]),
    ]:
        src = archive(name, sha, f"{release}/{tag}/{name}")
        base = name.removesuffix(".tar.bz2") + "/" + prefix
        wanted = {base + filename: folder / filename for filename in files}
        with tarfile.open(src, "r|bz2") as tar:
            for member in tar:
                if member.name in wanted and member.isfile():
                    with tar.extractfile(member) as data, wanted.pop(member.name).open("wb") as out:
                        shutil.copyfileobj(data, out)
        if wanted:
            raise RuntimeError(f"Missing voice assets in {name}: {list(wanted)}")


def copy_plugin_sources(dest):
    """The runtime catalog is embedded. Include only its declared rebuild inputs."""
    root = ROOT / "plugins"
    for item in json.loads((root / "stock.json").read_text("utf8")):
        project = root / item["id"]
        bundle = json.loads((project / "bundle.json").read_text("utf8"))
        files = {"project.json", "bundle.json", *bundle["files"]}
        for modules in bundle.get("views", {}).values():
            files.update(modules)
        for source in bundle.get("json", {}).values():
            path = source.partition("#")[0]
            if not path.startswith("themes/"):
                files.add(path)
        for name in files:
            path = project / name
            if not path.resolve().is_relative_to(root.resolve()) or path.is_symlink() or ".." in path.parts:
                raise ValueError(f"Invalid plugin input {path}")
            out = dest / path.relative_to(ROOT)
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, out)


def copy_themes(dest):
    """Ship only stock themes, their source modules and declared assets."""
    for name in (ROOT / "source/themes.txt").read_text("utf8").splitlines():
        src = ROOT / "themes" / name
        out = dest / "themes" / name
        out.mkdir(parents=True)
        manifest = src / "manifest.json"
        shutil.copyfile(manifest, out / manifest.name)
        for module in src.iterdir():
            if module.suffix in (".js", ".jsx", ".ts", ".tsx", ".wgsl") and not module.name.endswith(".d.ts"):
                shutil.copyfile(module, out / module.name)
        for image in json.loads(manifest.read_text("utf8")).get("assets", []):
            if Path(image).name != image or not image.endswith(".png"):
                raise ValueError("Invalid theme asset")
            (out / "assets").mkdir(exist_ok=True)
            shutil.copyfile(src / "assets" / image, out / "assets" / image)


def main():
    CACHE.mkdir(parents=True, exist_ok=True)
    prepare(PINS, archive)
    prepare_voice("windows" if os.name == "nt" else "linux")


def notices(dest, target="x86_64-unknown-linux-gnu", windows=False):
    """Use the locked native dependency graph, not a prebuilt library's credits."""
    def packages(manifest, *features):
        graph = json.loads(subprocess.check_output([
            "cargo", "+" + BUILD["rust"], "metadata", *features, "--format-version", "1",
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
    (dest / "SOURCE.txt").write_text(
        "InkFlow | Rust packages, licenses and corresponding source\n"
        "Unmodified upstream packages. Dictionary notices are in resources/.\n\n"
        + "\n".join(sorted(index))
        + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--notices":
        notices(Path(sys.argv[2]))
    else:
        main()
