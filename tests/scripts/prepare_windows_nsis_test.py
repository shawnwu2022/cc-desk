import hashlib
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / "scripts/prepare-windows-nsis.py"
SPEC = importlib.util.spec_from_file_location("prepare_windows_nsis", HELPER)
nsis = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = nsis
SPEC.loader.exec_module(nsis)


class PrepareWindowsNsis(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.cache = self.root / "tauri"
        self.cache.mkdir()
        self.archive = self.root / "archive.zip"
        self.plugin = self.root / "plugin.dll"
        self.plugin.write_bytes(b"synthetic plugin")
        self.make_zip()

    def make_zip(self, *, extra=None, missing=None):
        with zipfile.ZipFile(self.archive, "w") as archive:
            for path in nsis.REQUIRED - {nsis.PLUGIN_PATH, missing}:
                archive.writestr(f"{nsis.ZIP_ROOT}/{path}", b"synthetic input")
            if extra:
                archive.writestr(extra, b"unexpected")

    def asset(self, path):
        data = path.read_bytes()
        return nsis.Asset("fixture", (), len(data), hashlib.sha1(data).hexdigest(), hashlib.sha256(data).hexdigest())

    def install(self):
        return nsis.install_verified(self.archive, self.plugin, self.cache, self.asset(self.archive), self.asset(self.plugin))

    def test_publishes_exact_tool_layout(self):
        target = self.install()
        self.assertEqual(target, self.cache / "NSIS")
        self.assertEqual((target / nsis.PLUGIN_PATH).read_bytes(), b"synthetic plugin")
        self.assertTrue(all((target / p).is_file() for p in nsis.REQUIRED))

    def test_rejects_wrong_hash_without_publishing(self):
        pin = self.asset(self.archive)
        corrupted = bytearray(self.archive.read_bytes())
        corrupted[-1] ^= 1
        self.archive.write_bytes(corrupted)
        with self.assertRaisesRegex(ValueError, "checksum"):
            nsis.install_verified(self.archive, self.plugin, self.cache, pin, self.asset(self.plugin))
        self.assertFalse((self.cache / "NSIS").exists())

    def test_rejects_wrong_plugin_without_publishing(self):
        pin = self.asset(self.plugin)
        data = self.plugin.read_bytes()
        self.plugin.write_bytes(data[:-1] + b"!")
        with self.assertRaisesRegex(ValueError, "checksum"):
            nsis.install_verified(self.archive, self.plugin, self.cache, self.asset(self.archive), pin)
        self.assertFalse((self.cache / "NSIS").exists())

    def test_existing_install_is_not_overwritten(self):
        target = self.cache / "NSIS"
        target.mkdir()
        marker = target / "untouched"
        marker.write_bytes(b"existing")
        with self.assertRaises(FileExistsError):
            self.install()
        self.assertEqual(marker.read_bytes(), b"existing")

    def test_rejects_traversal_and_missing_files(self):
        self.make_zip(extra=f"{nsis.ZIP_ROOT}/../escaped")
        with self.assertRaises(ValueError):
            self.install()
        self.assertFalse((self.cache / "escaped").exists())
        self.make_zip(missing="Bin/makensis.exe")
        with self.assertRaisesRegex(ValueError, "layout"):
            self.install()
        self.assertFalse((self.cache / "NSIS").exists())

    def test_retry_uses_only_pinned_transports_and_checks_download(self):
        asset = self.asset(self.plugin)
        asset = nsis.Asset(asset.name, ("https://github.com/fixture", "https://api.github.com/fixture"), asset.size, asset.sha1, asset.sha256)
        output = self.root / "download"
        attempts = []
        def get(args, *, check):
            attempts.append(args[-1])
            output.write_bytes(b"wrong" if len(attempts) == 1 else self.plugin.read_bytes())
        with patch.object(subprocess, "run", side_effect=get):
            nsis.download_verified(asset, output)
        self.assertEqual(attempts, list(asset.urls))
        self.assertEqual(output.read_bytes(), self.plugin.read_bytes())

    def test_official_layout_when_locally_supplied(self):
        archive = os.environ.get("CCDESK_NSIS_TEST_ZIP")
        plugin = os.environ.get("CCDESK_NSIS_TEST_DLL")
        if not archive or not plugin:
            self.skipTest("official fixtures are optional for the synthetic suite")
        target = nsis.install_verified(Path(archive), Path(plugin), self.cache)
        self.assertEqual((target / nsis.PLUGIN_PATH).stat().st_size, nsis.PLUGIN.size)


if __name__ == "__main__":
    unittest.main()
