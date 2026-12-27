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
from engine import notices  # noqa: E402


VERSION_INFO = json.loads((HERE / "version.json").read_text(encoding="utf-8"))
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
            if rel.as_posix() in ("Install.ps1", "Uninstall.ps1"):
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
    parser.add_argument("--test", action="store_true")
    parser.add_argument("--sign", action="store_true")
    args = parser.parse_args()
    if args.sign:
        if os.name != "nt" or args.target != "x86_64-pc-windows-msvc" or not args.test:
            parser.error("Signed candidates require the Windows MSVC build and --test")
        subprocess.run(signing_command(), check=True)
    out = ROOT / "build"
    if args.sign:
        out = out / "signed" / VERSION
    out.mkdir(parents=True, exist_ok=True)
    name = f"{PREFIX}-Preview"
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        for filename in ("InkFlow.exe", "InkFlow-TIP.dll", "InkFlow-Host.exe", "InkFlow-Panel.exe", "InkFlow-Smoke.exe",
                         "InkFlow-Settings.exe", "InkFlow-MCP.exe", "InkFlow-Dict.exe"):
            shutil.copyfile(args.binaries / filename, stage / filename)
        for filename in ("Install.ps1", "Uninstall.ps1", "Start.ps1", "Test.ps1", "Theme.ps1", "Settings.ps1"):
            shutil.copyfile(HERE / "installer" / filename, stage / filename)
        for filename in ("Check-Apps.ps1", "Check-Browser.html"):
            shutil.copyfile(HERE / "tests" / filename, stage / filename)
        shutil.copyfile(HERE / "README.md", stage / "README.md")
        data = stage / "resources"
        data.mkdir()
        for filename in ("msime-pinyin.db", "msime-english.db", "msime-bigram.bin",
                         "msime-trigram.bin", "msime-scowl_Copyright.txt", "README.md",
                         "sentence-model.safetensors"):
            shutil.copyfile(ROOT / "resources" / filename, data / filename)
        shutil.copytree(ROOT / "resources/licenses", data / "licenses")
        dictionaries = stage / "app/dictionaries"
        dictionaries.mkdir(parents=True)
        for key in ("technology", "office", "health", "gaming"):
            shutil.copyfile(ROOT / f"app/dictionaries/{key}.tsv", dictionaries / f"{key}.tsv")
        (stage / "examples").mkdir()
        shutil.copyfile(ROOT / "docs/moonrise.json", stage / "examples/moonrise.json")
        for rel in ("README.md", "example.tsx.txt", "graphics.ts", "sdk.tsx", "types.d.ts",
                    "tsconfig.json", "celadon/index.tsx", "celadon/manifest.json"):
            dst = stage / "sdk" / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / "sdk" / rel, dst)
        (stage / "source").mkdir()
        shutil.copyfile(ROOT / "source/pins.json", stage / "source/pins.json")
        themes = stage / "themes"
        for name in ("nocturne", "jade", "paper", "lilac", "blossom", "brass", "tide",
                     "apricot", "bamboo", "terminal", "dusk", "minimal", "glass",
                     "cyber", "orbit", "fan", "whale"):
            folder = themes / name
            folder.mkdir(parents=True)
            for filename in ["manifest.json", "index.tsx"] + (["palette.ts"] if name == "glass" else []):
                shutil.copyfile(ROOT / "themes" / name / filename, folder / filename)
        shutil.copytree(ROOT / "themes/whale/assets", themes / "whale/assets")
        # The gallery example also serves as a non-rectangular hit test.
        moon = json.loads((ROOT / "docs/moonrise.json").read_text(encoding="utf-8"))
        sample = themes / "moonrise"
        sample.mkdir()
        (sample / "manifest.json").write_text(json.dumps(moon["manifest"], ensure_ascii=False), encoding="utf-8")
        (sample / "index.tsx").write_text(moon["tsx"], encoding="utf-8")
        shutil.copytree(ROOT / "licenses/renderer", stage / "licenses/renderer")
        notices(stage / "licenses/rust", target=args.target, windows=True)
        shutil.copy(ROOT / "licenses/sentence-model-Apache-2.0.txt", stage / "licenses")
        shutil.copy(ROOT / "source/sound/samples/KEYBOARDS.md", stage / "licenses")
        if args.sign:
            for file in sorted(stage.iterdir()):
                if file.suffix.lower() in (".dll", ".exe", ".ps1"):
                    sign(file)
        payload = {f.relative_to(stage).as_posix(): digest(f)
                   for f in sorted(stage.rglob("*")) if f.is_file()}
        if args.test:
            subprocess.run(["powershell.exe", "-NoProfile", "-File", str(stage / "Test.ps1")], check=True)
            subprocess.run([sys.executable, "-B", str(HERE / "tests/desktop.py"), str(stage)],
                           timeout=120, check=True)
            if payload != {f.relative_to(stage).as_posix(): digest(f)
                           for f in stage.rglob("*") if f.is_file()}:
                raise RuntimeError("Tests modified the staged package")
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
            "build_tests": args.test, "sha256": hashes, "payload": payload,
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
