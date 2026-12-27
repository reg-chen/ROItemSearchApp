#!/usr/bin/env python3
"""Stage exact committed source data for a private portable desktop test.

No downloads, no updater, no Python runtime needed on the target PC.
The package destination must not already exist.
"""
import argparse
import hashlib
from pathlib import Path
import shutil

root = Path(__file__).resolve().parents[3]
manifest = root / 'rust/desktop/portable-data.txt'
parser = argparse.ArgumentParser()
parser.add_argument('destination', type=Path)
args = parser.parse_args()
files = [line.strip() for line in manifest.read_text(encoding='utf-8').splitlines() if line.strip()]
assert len(files) == len(set(files)) and all(Path(name).name == name and name not in {'.', '..'} for name in files)
source = root / 'data'
for name in files:
    file = source / name
    if file.is_symlink() or not file.is_file() or file.stat().st_size > 64*1024*1024:
        raise SystemExit(f'invalid source: {name}')
args.destination.mkdir(parents=True, exist_ok=False)
data = args.destination / 'data'
data.mkdir()
checks = []
for name in files:
    dest = data / name
    shutil.copyfile(source / name, dest)
    digest = hashlib.sha256(dest.read_bytes()).hexdigest()
    checks.append(f'{digest}  data/{name}\n')
shutil.copyfile(root / 'LICENSE', args.destination / 'LICENSE')
shutil.copyfile(root / 'README.md', args.destination / 'SOURCE-README.md')
(args.destination / 'DATA-SHA256.txt').write_text(''.join(checks), encoding='utf-8')
(args.destination / 'PORTABLE-TEST.txt').write_text('''ROItemSearchApp Rust portable test build

Extract all files into a new folder, keep the data directory adjacent to the EXE, then launch it.
The shipped data is the existing project data snapshot. No network download, updater or install is needed.
Damage calculation is not connected in this test build. Actual searchable catalog, compatibility and file services are loaded from local data. Native data-folder selection remains available for overrides.
See LICENSE and SOURCE-README.md for the original project's license and third-party data notices. This package does not change third-party content ownership.
''',encoding='utf-8')
print(f'{len(files)} data files, {sum((data/name).stat().st_size for name in files)} bytes')
