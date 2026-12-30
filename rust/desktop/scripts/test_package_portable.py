import importlib.util
import os
from pathlib import Path
import struct
import tempfile
import unittest
import zipfile

spec = importlib.util.spec_from_file_location("package_portable", Path(__file__).with_name("package-portable.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class PortableZipTest(unittest.TestCase):
    def test_contents_and_absolute_times(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stage = root / "portable"
            (stage / "data").mkdir(parents=True)
            items = {"ROItemSearchApp.exe": b"fake exe", "data/測試.json": b"{}"}
            timestamp = 1798672647123456700
            for name, contents in items.items():
                path = stage / name
                path.write_bytes(contents)
                os.utime(path, ns=(timestamp, timestamp))
            archive_path = root / "portable.zip"
            module.package(stage, archive_path)
            with zipfile.ZipFile(archive_path) as archive:
                self.assertEqual(archive.testzip(), None)
                self.assertEqual(set(archive.namelist()), set(items))
                for name, contents in items.items():
                    self.assertEqual(archive.read(name), contents)
                    info = archive.getinfo(name)
                    self.assertEqual(struct.unpack_from("<HHBI", info.extra), (0x5455, 5, 1, timestamp // 10**9))
                    actual = (stage / name).stat().st_mtime_ns
                    self.assertEqual(struct.unpack_from("<HHIHHQ", info.extra, 9),
                                     (0x000A, 32, 0, 1, 24, module.filetime(actual)))
                    # Same absolute mtime must occur in local and central headers.
                    with archive_path.open("rb") as reader:
                        reader.seek(info.header_offset)
                        header = reader.read(30)
                        fname_len, extra_len = struct.unpack_from("<HH", header, 26)
                        reader.read(fname_len)
                        self.assertEqual(reader.read(extra_len), info.extra)

    def test_refuse_overwrite_and_nested_archive(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stage = root / "portable"
            stage.mkdir()
            self.assertRaises(ValueError, module.package, stage, stage / "self.zip")
            archive = root / "exists.zip"
            archive.write_bytes(b"keep")
            self.assertRaises(FileExistsError, module.package, stage, archive)
            self.assertEqual(archive.read_bytes(), b"keep")

if __name__ == "__main__":
    unittest.main()
