"""Exercise the editor's model without installing anything or starting GNOME."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "app"))

import designer
import library
import theme


class ThemeTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name) / "inkflow"
        self.enterContext(patch.object(theme, "root", base))
        self.enterContext(
            patch.multiple(library, BASE=base, HOME=base.parent / "inkflow-studio")
        )
        (base / "themes").mkdir(parents=True)
        library.put(base / ".managed", library.IDENT)

    def test_theme_files_round_trip(self):
        for key in library.STOCK:
            with self.subTest(key=key):
                original = library.original(key)
                restored = designer.parse(designer.serialize(original))
                self.assertEqual(library.conf(original), library.conf(restored))
                self.assertEqual(original["index.tsx"], restored["index.tsx"])
                self.assertEqual(original.get("palette.ts"), restored.get("palette.ts"))

    def test_draft_history_and_external_changes(self):
        original = library.original("glass")
        edit = {**original, "palette.ts": original["palette.ts"] + "\n"}
        library.store_draft("glass", edit)
        self.assertEqual(library.draft("glass"), edit)
        key = library.save("glass", edit)
        self.assertNotIn(key, library.STOCK)
        self.assertEqual(library.current(), key)
        self.assertEqual(library.draft("glass"), original)
        library.save(key, original)
        self.assertEqual(library.load(library.history(key)[0]), edit)
        path = library.BASE / "themes" / key / "index.tsx"
        library.put(path, "external edit")
        with self.assertRaises(ValueError):
            library.save(key, edit)
        self.assertEqual(path.read_text(), "external edit")

    def test_import_creates_separate_draft(self):
        files = library.original("fan")
        data = {"manifest": library.conf(files), "tsx": files["index.tsx"]}
        entry = designer.parse(json.dumps(data))
        key = library.create_design(entry)
        self.assertEqual(library.draft(key), entry)
        self.assertNotEqual(library.current(), key)
