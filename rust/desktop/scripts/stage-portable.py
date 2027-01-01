#!/usr/bin/env python3
"""Stage exact committed source data for a private portable desktop test.

Staging performs no downloads; no Python runtime needed on the target PC.
The package destination must not already exist.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(root / 'rust'))
from data_inventory import portable_assets, checked_asset

parser = argparse.ArgumentParser()
parser.add_argument('destination', type=Path)
args = parser.parse_args()
profile = root / 'rust/data'
registry = json.loads((profile / 'json/rulesets.json').read_text(encoding='utf-8'))
selected = next(p for p in registry['profiles'] if p['id'] == registry['default_ruleset_id'])
assets = list(portable_assets(root, selected))
assets.append(('data/ruleset/json/rulesets.json', profile / 'json/rulesets.json', None))
# Validate the whole inventory before creating the output directory.
checked = [(relative, source, checked_asset(source, expected, 1024**2 if relative.startswith('data/monster/') else 64*1024**2))
           for relative, source, expected in assets]
args.destination.mkdir(parents=True, exist_ok=False)
checks = []
files = []
for relative, source, (size, digest) in checked:
    dest = args.destination / relative
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, dest)
    checks.append(f'{digest}  {relative}\n')
    if relative.count('/') == 1:
        files.append((relative, size))
shutil.copyfile(root / 'LICENSE', args.destination / 'LICENSE')
shutil.copyfile(root / 'README.md', args.destination / 'SOURCE-README.md')
subprocess.run([sys.executable, str(root / 'rust/desktop/scripts/third-party-notices.py'), str(args.destination / 'THIRD_PARTY_LICENSES.txt')], check=True)
(args.destination / 'DATA-SHA256.txt').write_text(''.join(checks), encoding='utf-8')
(args.destination / 'PORTABLE-TEST.txt').write_text('''ROItemSearchApp Rust portable test build

Extract all files into a new folder, keep the data directory adjacent to the EXE, then launch it.
The shipped data is the existing project data snapshot. Replace an updated ruleset asset together with its matching json/rulesets.json manifest while the application is closed; restart to load the verified snapshot. The updater is user-initiated; a configured test branch supplies data only, and the app checks for program updates only when explicitly enabled.
The desktop uses the shared Rust calculation facade, searchable catalog, compatibility and native file services. Incomplete or unsupported scenarios are reported explicitly. Native data-folder selection remains available for overrides.
See LICENSE, SOURCE-README.md and THIRD_PARTY_LICENSES.txt for project, third-party data, and locked dependency notices. This package does not change third-party content ownership.
''',encoding='utf-8')
print(f'{len(files)} data files, {sum(size for _, size in files)} bytes')
