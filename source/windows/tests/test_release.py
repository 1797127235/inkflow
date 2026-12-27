"""Exercise the offline distribution checks with small disposable files."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "release"))
from verify import EXE, ZIP, PREFIX, REQUIRED, verify  # noqa: E402


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / EXE).write_bytes(b"setup")
        self.members = dict.fromkeys(REQUIRED, b"test")
        self.write()

    def write(self):
        with zipfile.ZipFile(self.root / ZIP, "w") as bundle:
            for name, data in self.members.items():
                bundle.writestr(f"{Path(ZIP).stem}/{name}", data)
        hashes = {n: hashlib.sha256((self.root / n).read_bytes()).hexdigest() for n in [EXE, ZIP]}
        manifest = {
            "version": "test", "signature": "unsigned", "sha256": hashes,
            "payload": {n: hashlib.sha256(v).hexdigest() for n, v in self.members.items()},
        }
        (self.root / f"{PREFIX}-manifest.json").write_text(json.dumps(manifest))
        (self.root / f"{PREFIX}-SHA256.txt").write_text("".join(f"{h}  {n}\n" for n, h in hashes.items()))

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
