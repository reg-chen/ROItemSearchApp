#!/usr/bin/env python3
"""Stage exact committed source data for a private portable desktop test.

No downloads, no updater, no Python runtime needed on the target PC.
The package destination must not already exist.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[3]
manifest = root / 'rust/data/official-inputs.txt'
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
# Committed frozen monster snapshots are explicit offline inputs, not live API data.
monster_source = source / 'monster'
monster_dest = data / 'monster'
monster_dest.mkdir()
for file in sorted(monster_source.glob('*.json')):
    if file.is_symlink() or not file.is_file() or not file.stem.isascii() or not file.stem.isdecimal() or file.stat().st_size > 1024*1024:
        raise SystemExit(f'invalid monster snapshot: {file.name}')
    dest = monster_dest / file.name
    shutil.copyfile(file, dest)
    checks.append(f'{hashlib.sha256(dest.read_bytes()).hexdigest()}  data/monster/{file.name}\n')
# Versioned Core ruleset is an independently replaceable portable component.
# The native boundary reads and verifies these bytes once at startup, not per calculation.
profile = root / 'rust/data'
registry = json.loads((profile / 'json/rulesets.json').read_text(encoding='utf-8'))
selected = next(p for p in registry['profiles'] if p['id'] == registry['default_ruleset_id'])
assets = [('json/' + a['path'], a['sha256']) for a in selected['catalogs'].values()]
assets += [(a['path'], a['sha256']) for a in selected['custom_lua']]
assets += [('json/rulesets.json', None)]
custom_originals = {
    f'lua/custom/{name}': root / 'data' / name
    for name in ['USER_EquipmentProperties.lua', 'USER_SkillTriggers.lua', 'USER_AttackTriggers.lua']
}
for relative, expected in assets:
    src = custom_originals.get(relative, profile / relative)
    if src.is_symlink() or not src.is_file() or src.stat().st_size > 64*1024*1024:
        raise SystemExit(f'invalid ruleset asset: {relative}')
    digest = hashlib.sha256(src.read_bytes()).hexdigest()
    if expected is not None and expected != digest:
        raise SystemExit(f'ruleset asset hash mismatch: {relative}')
    dest = data / 'ruleset' / relative
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)
    checks.append(f'{digest}  data/ruleset/{relative}\n')
shutil.copyfile(root / 'LICENSE', args.destination / 'LICENSE')
shutil.copyfile(root / 'README.md', args.destination / 'SOURCE-README.md')
subprocess.run([sys.executable, str(root / 'rust/desktop/scripts/third-party-notices.py'), str(args.destination / 'THIRD_PARTY_LICENSES.txt')], check=True)
(args.destination / 'DATA-SHA256.txt').write_text(''.join(checks), encoding='utf-8')
(args.destination / 'PORTABLE-TEST.txt').write_text('''ROItemSearchApp Rust portable test build

Extract all files into a new folder, keep the data directory adjacent to the EXE, then launch it.
The shipped data is the existing project data snapshot. Replace an updated ruleset asset together with its matching json/rulesets.json manifest while the application is closed; restart to load the verified snapshot. No network download, updater or install is needed.
The desktop uses the shared Rust calculation facade, searchable catalog, compatibility and native file services. Incomplete or unsupported scenarios are reported explicitly. Native data-folder selection remains available for overrides.
See LICENSE, SOURCE-README.md and THIRD_PARTY_LICENSES.txt for project, third-party data, and locked dependency notices. This package does not change third-party content ownership.
''',encoding='utf-8')
print(f'{len(files)} data files, {sum((data/name).stat().st_size for name in files)} bytes')
