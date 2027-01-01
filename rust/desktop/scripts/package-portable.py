#!/usr/bin/env python3
"""Write a portable ZIP with absolute timestamps for cross-time-zone extraction."""
import argparse
from pathlib import Path
import shutil
import struct
import zipfile

# ZIP's original DOS timestamp lacks a time zone. Emit standard extended UTC
# timestamps and NTFS FILETIME (100 ns since 1601) for Windows extractors too.
FILETIME_EPOCH = 116444736000000000

def filetime(ns):
    return FILETIME_EPOCH + ns // 100

def timestamp_fields(stat):
    mtime = stat.st_mtime_ns // 1_000_000_000
    extended = struct.pack("<HHBI", 0x5455, 5, 1, mtime) if 0 <= mtime <= 0x7fffffff else b""
    birth = getattr(stat, "st_birthtime_ns", stat.st_mtime_ns)
    ntfs = struct.pack("<HHIHHQQQ", 0x000A, 32, 0, 1, 24,
                       filetime(stat.st_mtime_ns), filetime(stat.st_atime_ns), filetime(birth))
    return extended + ntfs

def package(source, destination):
    source, destination = source.resolve(), destination.resolve()
    if not source.is_dir() or destination.is_relative_to(source):
        raise ValueError("use an existing package directory and an external ZIP destination")
    with zipfile.ZipFile(destination, "x", compression=zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(source.rglob("*")):
            if path.is_symlink():
                raise ValueError(f"unexpected symlink in package: {path}")
            if not path.is_file():
                continue
            info = zipfile.ZipInfo.from_file(path, path.relative_to(source).as_posix(),
                                             strict_timestamps=False)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.extra = timestamp_fields(path.stat())
            with path.open("rb") as reader, archive.open(info, "w") as writer:
                shutil.copyfileobj(reader, writer)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    package(args.source, args.destination)
