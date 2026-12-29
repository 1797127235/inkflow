"""Verify a local Windows distribution. Never execute binaries from the ZIP."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import subprocess
import tempfile
import zipfile

PREFIX = "InkFlow-Windows11-x64"
EXE = PREFIX + "-Setup.exe"
ZIP = PREFIX + "-Preview.zip"
CODE = {".exe", ".dll", ".ps1"}
TOOLS = json.loads((Path(__file__).resolve().parents[1] / "artifacts.json").read_text("utf8"))
BINARIES = set(TOOLS["native"]) | {f"InkFlow-{tool}.exe" for tool in TOOLS["platform"] + TOOLS["desktop"] + TOOLS["shared"] if tool not in ("Voice","Worker-asr")}
ZIP_ONLY = ("Install.ps1", "Uninstall.ps1")
REQUIRED = BINARIES | {*ZIP_ONLY, "README.md", "licenses/windinput/LICENSE"}
REQUIRED.update({"workers/InkFlow-Voice.exe", "workers/InkFlow-Worker-asr.exe", "workers/sherpa-onnx-c-api.dll", "workers/onnxruntime.dll",
                 "workers/onnxruntime_providers_shared.dll",
                 "resources/voice/encoder.int8.onnx", "resources/voice/decoder.onnx",
                 "resources/voice/joiner.int8.onnx", "resources/voice/tokens.txt", "resources/voice/bpe.vocab"})
REQUIRED.update({"resources/rime/bin/inkflow-rime.exe", "resources/rime/bin/rime.dll",
                 "resources/rime/data/lua/inkflow.lua", "resources/rime/data/lua/inkflow_terms.lua",
                 "resources/rime/data/build/rime_ice.table.bin",
                 "resources/rime/data/build/rime_ice_ro.schema.yaml"})


def check(ok, message):
    if not ok:
        raise ValueError(message)


def signature(path, thumbprint):
    subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-File",
                    str(Path(__file__).resolve().with_name("Sign.ps1")), "-VerifyOnly",
                    "-Path", str(path), "-Thumbprint", thumbprint], check=True)


def verify(root, thumbprint=None, installed=None):
    manifest = json.loads((root / f"{PREFIX}-manifest.json").read_text(encoding="utf-8"))
    check(set(manifest["sha256"]) == {EXE, ZIP}, "Missing distribution")
    checksums = (root / f"{PREFIX}-SHA256.txt").read_text(encoding="ascii").splitlines()
    expected = []
    for name in (EXE, ZIP):
        with (root / name).open("rb") as f:
            sha = hashlib.file_digest(f, "sha256").hexdigest()
        check(sha == manifest["sha256"][name], f"SHA256 mismatch for {name}")
        expected.append(f"{sha}  {name}")
    check(checksums == expected, "Checksum list mismatch")
    if thumbprint:
        check(manifest["signature"] == "authenticode"
              and manifest["target"] == "x86_64-pc-windows-msvc"
              and (manifest["publisher_thumbprint"] or "").upper() == thumbprint.upper(),
              "Expected a signed MSVC candidate for this publisher")
        check(os.name == "nt", "Authenticode verification requires Windows")
        signature(root / EXE, thumbprint)
    files = manifest["payload"]
    check(REQUIRED.issubset(files), "Incomplete payload")
    with zipfile.ZipFile(root / ZIP) as z, tempfile.TemporaryDirectory() as tmp:
        prefix = Path(ZIP).stem + "/"
        check(len(z.infolist()) == len(files) == len({p.casefold() for p in files}),
              "Duplicate or missing ZIP entries")
        seen = set()
        for entry in z.infolist():
            name = entry.filename.removeprefix(prefix)
            check(entry.filename.startswith(prefix) and name in files and name not in seen
                  and PureWindowsPath(name).as_posix() == name and not name.startswith("/")
                  and ".." not in name.split("/") and ":" not in name, "Unexpected ZIP entry")
            seen.add(name)
            with z.open(entry) as f:
                check(hashlib.file_digest(f, "sha256").hexdigest() == files[name], f"Changed {name}")
            if name in BINARIES:
                with z.open(entry) as f:
                    header = f.read(64)
                    check(len(header) == 64 and header[:2] == b"MZ", f"Missing DOS header in {name}")
                    f.seek(int.from_bytes(header[60:], "little"))
                    machine = 0x14c if name.startswith("x86/") else 0x8664
                    check(f.read(6) == b"PE\0\0" + machine.to_bytes(2, "little"),
                          f"Wrong PE architecture in {name}")
            suffix = Path(name).suffix.lower()
            if thumbprint and suffix in CODE:
                copy = Path(tmp) / ("verify" + suffix)
                copy.write_bytes(z.read(entry))
                signature(copy, thumbprint)
            if installed and name not in ("Install.ps1", "Uninstall.ps1"):
                with (installed / name).open("rb") as f:
                    check(hashlib.file_digest(f, "sha256").hexdigest() == files[name],
                          f"Installed file mismatch for {name}")
    if installed:
        check((installed / "Uninstall.exe").is_file(), "Missing NSIS uninstaller")
        if thumbprint:
            signature(installed / "Uninstall.exe", thumbprint)
    print(manifest["version"], len(files), "files OK.",
          "Publisher and timestamps verified." if thumbprint else "Hash checks only. Publisher not verified.")
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--publisher", help="Expected certificate thumbprint. Require signed Windows build.")
    parser.add_argument("--installed", type=Path, help="Also compare the NSIS installation against the ZIP.")
    args = parser.parse_args()
    if args.publisher is not None and not args.publisher.strip():
        parser.error("Expected a non-empty certificate thumbprint")
    verify(args.directory, args.publisher, args.installed)
