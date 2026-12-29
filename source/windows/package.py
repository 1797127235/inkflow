"""Stage and verify the Windows x64 package, with the same pinned resources as Linux."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent))
from engine import copy_themes, notices  # noqa: E402
from release.version import versions  # noqa: E402
from release.verify import BINARIES, ZIP_ONLY  # noqa: E402


VERSION_INFO = versions()
VERSION = VERSION_INFO["version"]
FILEVERSION = VERSION_INFO["fileVersion"]
PREFIX = "InkFlow-Windows11-x64"
SIGN_SCRIPT = HERE / "release/Sign.ps1"


def digest(file):
    with file.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def signing_command():
    return ["powershell.exe", "-NoProfile", "-NonInteractive", "-File", str(SIGN_SCRIPT)]


def sign(path):
    subprocess.run([*signing_command(), "-Path", str(path)], check=True)


def installer(stage: Path, signer=None) -> Path:
    compiler = shutil.which("makensis")
    if not compiler:
        for key in ("ProgramFiles(x86)", "ProgramFiles"):
            path = Path(os.environ.get(key, "")) / "NSIS" / "makensis.exe"
            if path.is_file():
                compiler = str(path)
                break
    if not compiler:
        raise RuntimeError("Install NSIS 3 with the Simplified Chinese language files.")
    # Only remove known payload files. Leave user additions and data intact.
    remove = stage.parent / "remove.nsh"
    with remove.open("w", encoding="utf-8-sig") as f:
        for item in sorted(stage.rglob("*"), reverse=True):
            rel = item.relative_to(stage)
            if rel.as_posix() in ZIP_ONLY:
                continue
            name = str(rel).replace("/", "\\").replace("$", "$$")
            verb = "RMDir" if item.is_dir() else "Delete /REBOOTOK"
            print(f'{verb} "$INSTDIR\\{name}"', file=f)
    result = stage.parent / f"{PREFIX}-Setup.exe"
    flag = "/" if os.name == "nt" else "-"
    signing = [f"{flag}DSIGN_UNINSTALL={signer}"] if signer else []
    subprocess.run([compiler, flag+"V2", *signing, f"{flag}DVERSION={VERSION}",
                    f"{flag}DFILEVERSION={FILEVERSION}", f"{flag}DSTAGE={stage}", f"{flag}DOUTPUT={result}",
                    f"{flag}DREMOVE={remove}", str(HERE / "installer/InkFlow.nsi")], check=True)
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binaries", type=Path)
    parser.add_argument("target", choices=["x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu"])
    parser.add_argument("--sign", action="store_true")
    args = parser.parse_args()
    if args.sign:
        if os.name != "nt" or args.target != "x86_64-pc-windows-msvc":
            parser.error("Signed candidates require the Windows MSVC build")
        subprocess.run(signing_command(), check=True)
    out = ROOT / "build"
    if args.sign:
        out = out / "signed" / VERSION
    out.mkdir(parents=True, exist_ok=True)
    name = f"{PREFIX}-Preview"
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        for filename in sorted(BINARIES):
            shutil.copyfile(args.binaries / filename, stage / filename)
        for filename in (*ZIP_ONLY, "Start.ps1", "Settings.ps1"):
            shutil.copyfile(HERE / "installer" / filename, stage / filename)
        shutil.copyfile(HERE / "README.md", stage / "README.md")
        data = stage / "resources"
        data.mkdir()
        shutil.copytree(ROOT / "resources/rime", data / "rime")
        shutil.copytree(ROOT / "resources/licenses/voice", data / "licenses/voice")
        shutil.copytree(ROOT / "resources/voice", data / "voice")
        voice = stage / "workers"
        voice.mkdir()
        shutil.copyfile(args.binaries / "InkFlow-Worker-asr.exe", voice / "InkFlow-Worker-asr.exe")
        shutil.copyfile(args.binaries / "InkFlow-Voice.exe", voice / "InkFlow-Voice.exe")
        for name in ("sherpa-onnx-c-api.dll", "onnxruntime.dll", "onnxruntime_providers_shared.dll"):
            shutil.copyfile(ROOT / "source/build/voice/windows" / name, voice / name)
        (stage / "examples").mkdir()
        shutil.copyfile(ROOT / "docs/moonrise.json", stage / "examples/moonrise.json")
        for rel in ("README.md", "native.json", "shader.json", "example.tsx.txt", "graphics.ts", "sdk.tsx", "types.d.ts",
                    "tsconfig.json", "celadon/index.tsx", "celadon/manifest.json"):
            dst = stage / "sdk" / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / "sdk" / rel, dst)
        (stage / "source").mkdir()
        shutil.copyfile(ROOT / "source/pins.json", stage / "source/pins.json")
        themes = stage / "themes"
        copy_themes(stage)
        moon = json.loads((ROOT / "docs/moonrise.json").read_text(encoding="utf-8"))
        sample = themes / "moonrise"
        sample.mkdir()
        (sample / "manifest.json").write_text(json.dumps(moon["manifest"], ensure_ascii=False), encoding="utf-8")
        for name, text in moon["files"].items():
            (sample / name).write_text(text, encoding="utf-8")
        shutil.copytree(ROOT / "licenses/renderer", stage / "licenses/renderer")
        notices(stage / "licenses/rust", target=args.target, windows=True)
        shutil.copy(ROOT / "source/sound/samples/KEYBOARDS.md", stage / "licenses")
        # Both manual installation scripts use the same staged file list.
        files = sorted(p.relative_to(stage).as_posix() for p in stage.rglob("*")
                       if p.is_file() and p.relative_to(stage).as_posix() not in ZIP_ONLY)
        inventory = "@(" + ", ".join("'" + f.replace("'", "''") + "'" for f in files) + ")"
        for name in ZIP_ONLY:
            script = stage / name
            body = script.read_text("utf8")
            if body.count("@() # PACKAGE_FILES") != 1:
                raise ValueError("Missing installation manifest marker")
            script.write_text(body.replace("@() # PACKAGE_FILES", inventory), "utf-8-sig")
        if args.sign:
            for file in sorted(stage.rglob("*")):
                if file.suffix.lower() in (".dll", ".exe", ".ps1"):
                    sign(file)
        payload = {f.relative_to(stage).as_posix(): digest(f)
                   for f in sorted(stage.rglob("*")) if f.is_file()}
        # Vendored notices may carry a normalized Unix epoch, earlier than ZIP permits.
        archive = stage.with_suffix(".zip")
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, strict_timestamps=False) as bundle:
            for file in sorted(stage.rglob("*")):
                if file.is_file():
                    bundle.write(file, file.relative_to(tmp))
        command = subprocess.list2cmdline([*signing_command(), "-Uninstaller", "-Path"]) if args.sign else None
        setup = installer(stage, command)
        if args.sign:
            sign(setup)
        hashes = {file.name: digest(file) for file in (setup, archive)}
        manifest = stage.parent / f"{PREFIX}-manifest.json"
        manifest.write_text(json.dumps({
            "version": VERSION, "target": args.target,
            "signature": "authenticode" if args.sign else "unsigned",
            "publisher_thumbprint": os.getenv("INKFLOW_SIGN_THUMBPRINT") if args.sign else None,
            "sha256": hashes, "payload": payload,
        }, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        sums = stage.parent / f"{PREFIX}-SHA256.txt"
        sums.write_text("".join(f"{value}  {name}\n" for name, value in hashes.items()),
                        encoding="ascii", newline="\n")
        verify = [sys.executable, "-B", str(HERE / "release/verify.py"), tmp]
        if args.sign:
            verify.extend(["--publisher", os.environ["INKFLOW_SIGN_THUMBPRINT"]])
        subprocess.run(verify, check=True)
        for artifact in (setup, archive, manifest, sums):
            artifact.replace(out / artifact.name)
            print(out / artifact.name)
        print(sums.name, hashes)


if __name__ == "__main__":
    main()
