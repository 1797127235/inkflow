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
REQUIRED = {"InkFlow.exe", "InkFlow-TIP.dll", "Install.ps1", "Uninstall.ps1",
            "Test.ps1", "Check-Apps.ps1", "Check-Browser.html", "README.md"}
REQUIRED.update(f"InkFlow-{tool}.exe" for tool in ("Settings", "Host", "Panel", "MCP", "Dict", "Smoke"))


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
        check(manifest["signature"] == "authenticode" and manifest["build_tests"] is True
              and manifest["target"] == "x86_64-pc-windows-msvc"
              and (manifest["publisher_thumbprint"] or "").upper() == thumbprint.upper(),
              "Expected a signed, tested MSVC candidate for this publisher")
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
