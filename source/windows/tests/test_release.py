"""Exercise the offline distribution checks with small disposable files."""
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "release"))
import publish  # noqa: E402
from verify import EXE, ZIP, PREFIX, REQUIRED, verify  # noqa: E402


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / EXE).write_bytes(b"setup")
        self.members = dict.fromkeys(REQUIRED, b"test")
        self.write()

    def write(self, version="test", tested=True):
        with zipfile.ZipFile(self.root / ZIP, "w") as bundle:
            for name, data in self.members.items():
                bundle.writestr(f"{Path(ZIP).stem}/{name}", data)
        hashes = {n: hashlib.sha256((self.root / n).read_bytes()).hexdigest() for n in [EXE, ZIP]}
        manifest = {
            "version": version, "signature": "unsigned", "sha256": hashes,
            "build_tests": tested, "target": "x86_64-pc-windows-msvc",
            "payload": {n: hashlib.sha256(v).hexdigest() for n, v in self.members.items()},
        }
        (self.root / f"{PREFIX}-manifest.json").write_text(json.dumps(manifest))
        (self.root / f"{PREFIX}-SHA256.txt").write_text("".join(f"{h}  {n}\n" for n, h in hashes.items()))

    def test_tag_versions(self):
        for tag, numeric, preview in [
            ("v0.5.0-preview.1", "0.5.0.1", True),
            ("v1.2.3-rc.2+build.4", "1.2.3.2", True),
            ("v1.2.3-beta", "1.2.3.0", True),
            ("v1.2.3+build-4", "1.2.3.0", False),
            ("v1.2.3", "1.2.3.0", False),
        ]:
            with self.subTest(tag=tag):
                version, prerelease = publish.parse_tag(tag)
                self.assertEqual(version, {"version": tag[1:], "fileVersion": numeric})
                self.assertEqual(prerelease, preview)
                self.write(tag[1:])
                cmd = publish.release_command(self.root, tag, "owner/repo", "42")
                self.assertEqual(cmd[:4], ["gh", "release", "create", tag])
                self.assertIn("--verify-tag", cmd)
                self.assertEqual("--prerelease" in cmd, preview)
                self.assertEqual("--latest=false" in cmd, preview)
                self.assertEqual(cmd[-4:], [str(self.root / n) for n in publish.ASSETS])

    def test_reject_invalid_tags(self):
        for tag in ["main", "v1.2", "v1.02.3", "v1.2.3-rc.01", "v1.2.3-", "v1.2.3/a",
                    "v1.2.3-rc..2", "v65536.0.0", "v1.0.0-beta.65536"]:
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                publish.parse_tag(tag)

    def test_reject_mismatched_or_untested_package(self):
        for version, tested in [("1.2.3-rc.1", True), ("1.2.3", False)]:
            self.write(version, tested)
            with self.assertRaisesRegex(ValueError, "tested unsigned MSVC"):
                publish.release_command(self.root, "v1.2.3", "owner/repo", "42")

    def test_moved_tag_blocks_release(self):
        self.write("1.2.3")
        env = dict(GITHUB_EVENT_NAME="push", GITHUB_REF_TYPE="tag", GITHUB_REF_NAME="v1.2.3",
                   GITHUB_SHA="original", GITHUB_REPOSITORY="owner/repo", GITHUB_RUN_ID="42")
        with (patch.dict(os.environ, env), patch.object(sys, "argv", ["publish.py", "publish", str(self.root)]),
              patch("publish.subprocess.check_output", return_value="moved"), patch("publish.subprocess.run") as run):
            with self.assertRaisesRegex(RuntimeError, "tested commit"):
                publish.main()
            run.assert_not_called()

    def test_unsigned_is_not_a_release(self):
        verify(self.root)
        with self.assertRaisesRegex(ValueError, "signed"):
            verify(self.root, "A" * 40)

    def test_mixed_artifacts(self):
        (self.root / EXE).write_bytes(b"other setup")
        with self.assertRaisesRegex(ValueError, "SHA256"):
            verify(self.root)

    def test_missing_dll(self):
        del self.members["InkFlow-TIP.dll"]
        self.write()
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            verify(self.root)

    def test_unexpected_path(self):
        self.members["../unlisted"] = b""
        self.write()
        with self.assertRaisesRegex(ValueError, "Unexpected ZIP entry"):
            verify(self.root)

    def test_installed_payload(self):
        folder = self.root / "installed"
        folder.mkdir()
        for name, data in self.members.items():
            if name not in ("Install.ps1", "Uninstall.ps1"):
                (folder / name).write_bytes(data)
        (folder / "Uninstall.exe").write_bytes(b"uninstall")
        verify(self.root, installed=folder)
        (folder / "InkFlow.exe").write_bytes(b"other version")
        with self.assertRaisesRegex(ValueError, "Installed file mismatch"):
            verify(self.root, installed=folder)


if __name__ == "__main__":
    unittest.main()
