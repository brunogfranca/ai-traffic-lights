"""Tests for scripts/release.py. Run: python3 -m unittest scripts/test_release.py"""
import json
import pathlib
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import release  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILES = ["app/src-tauri/tauri.conf.json", "app/src-tauri/Cargo.toml", "Cargo.lock"]


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        for f in FILES:
            (self.tmp / f).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / f, self.tmp / f)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def test_sets_version_in_both_files(self):
        release.set_version(self.tmp, "9.87.6")
        conf = json.loads((self.tmp / FILES[0]).read_text(encoding="utf-8"))
        self.assertEqual(conf["version"], "9.87.6")
        self.assertIn('\nversion = "9.87.6"\n', (self.tmp / FILES[1]).read_text(encoding="utf-8"))
        lock = (self.tmp / FILES[2]).read_text(encoding="utf-8")
        self.assertIn('name = "aitl-app"\nversion = "9.87.6"', lock)
        self.assertEqual(lock.count('version = "9.87.6"'), 1, "other packages untouched")

    def test_reads_current_version(self):
        self.assertEqual(release.current_version(self.tmp), json.loads((self.tmp / FILES[0]).read_text(encoding="utf-8"))["version"])
        release.set_version(self.tmp, "9.87.6")
        self.assertEqual(release.current_version(self.tmp), "9.87.6")

    def test_rejects_non_semver(self):
        for bad in ["1.2", "v9.87.6", "1.2.3-beta", ""]:
            with self.assertRaises(SystemExit):
                release.check_version(bad)
        release.check_version("0.1.0")

    def test_refuses_dirty_tree(self):
        with self.assertRaises(SystemExit):
            release.require_clean(" M app/ui/settings.js\n")
        release.require_clean("")


if __name__ == "__main__":
    unittest.main()
