#!/usr/bin/env python3
"""Mechanical Core relocation. Run once from a clean checkout; no data or formula changes."""
import hashlib
import json
import os
from pathlib import Path
import re
import sys

root = Path(sys.argv[1]).resolve()
src = root / "rust/src"
# Match actual current module boundaries. Mixed modules move intact, not split by
# individual functions. Root aliases preserve all current clients.
groups = {
    "calculation": ["attack", "combat_tables", "damage", "skill_formula", "skill_rules", "stats", "status", "timing"],
    "entities": ["equipment", "item_metadata", "legality", "monster", "rune_rules", "skill_tree", "skills"],
    "effects": ["aggregation", "buffs", "eval", "execute", "trigger_rules", "triggers"],
    "io": ["enchant_source", "item_info", "official_placement"],
}
move = {f"{n}.rs": f"core/{g}/{n}.rs" for g, names in groups.items() for n in names}
move.update({"effects.rs": "core/effects/lowering.rs", "loadout.rs": "core/loadout.rs"})
present = {p.name for p in src.glob("*.rs")}
expected = set(move) | {"lib.rs"}
if present != expected:
    raise SystemExit(f"source inventory differs: missing={expected-present}, extra={present-expected}; inspect and update mapping first")
for old, new in move.items():
    if (src/new).exists():
        raise SystemExit(f"destination exists: {new}")
# Preserve exact module payload except relative compile-time include paths.
include = re.compile(r'(include_(?:str|bytes)!\(\s*")([^"]+)(")')
manifest = []
for old, new in move.items():
    path, dest = src/old, src/new
    text = path.read_text(encoding="utf-8")
    changes = []
    def relocate(m):
        original = (path.parent / m.group(2)).resolve()
        if not original.is_file():
            raise SystemExit(f"unresolved include {path}: {m.group(2)}")
        target = os.path.relpath(original, dest.parent).replace(os.sep, "/")
        changes.append((m.group(2),target,str(original.relative_to(root))))
        return m.group(1) + target + m.group(3)
    relocated = include.sub(relocate,text)
    dest.parent.mkdir(parents=True,exist_ok=True)
    dest.write_text(relocated,encoding="utf-8")
    # Reversing just the literal path substitutions proves identical body.
    def revert(m):
        matches=[old for old,new,_ in changes if new==m.group(2)]
        return m.group(1)+matches[0]+m.group(3) if matches else m.group(0)
    assert include.sub(revert, relocated) == text
    manifest.append({"old":old,"new":new,"sha256_before":hashlib.sha256(text.encode()).hexdigest(),"sha256_normalized":hashlib.sha256(include.sub(revert,relocated).encode()).hexdigest(),"includes":changes})
    path.unlink()
for group,names in groups.items():
    mod=src/f"core/{group}/mod.rs"
    entries = [f"pub mod {name};" for name in names]
    if group=="calculation":
        entries.append("pub mod refinement;")
    if group=="entities":
        entries.extend(("pub mod build;","pub use build::{Build, Equipment, Id, ItemId, LookupError, MonsterId, SkillId, BUILD_VERSION, resolve_name};"))
    if group=="effects":
        entries.append("pub mod lowering;")
    if mod.exists():
        old=mod.read_text()
        mod.write_text(old.rstrip()+"\n"+"\n".join(entries)+"\n")
    else:
        mod.write_text(f"//! Core {group} modules.\n"+"\n".join(entries)+"\n")
core=src/"core/mod.rs"
body=core.read_text()
core.write_text(body.rstrip()+"\npub mod calculation;\npub mod entities;\npub mod effects;\npub mod loadout;\n")
lib=src/"lib.rs"
body=lib.read_text()
start=body.index("use std::num::{NonZeroU32, NonZeroU64};")
refine=body.index("/// Returns (DEF, RES)")
tests=body.index("#[cfg(test)]",refine)
build=body[start:refine]
armor=body[refine:tests]
(src/"core/entities/build.rs").write_text("//! Stable build IDs and shared domain records.\n"+build)
(src/"core/calculation/refinement.rs").write_text("//! Existing armor refinement calculation.\n"+armor)
assert (src/"core/entities/build.rs").read_text().split("\n",1)[1]==build
assert (src/"core/calculation/refinement.rs").read_text().split("\n",1)[1]==armor
manifest.append({"old":"lib.rs:build","new":"core/entities/build.rs","sha256_before":hashlib.sha256(build.encode()).hexdigest(),"sha256_normalized":hashlib.sha256(build.encode()).hexdigest()})
manifest.append({"old":"lib.rs:armor_bonus","new":"core/calculation/refinement.rs","sha256_before":hashlib.sha256(armor.encode()).hexdigest(),"sha256_normalized":hashlib.sha256(armor.encode()).hexdigest()})
prefix=body[:start]
# Explicit aliases, no glob imports or wildcard visibility expansion.
for old,new in move.items():
    old_name=Path(old).stem
    module=new.removesuffix(".rs").replace("/", "::")
    alias=f" as {old_name}" if Path(new).stem!=old_name else ""
    line=f"pub mod {old_name};"
    if prefix.count(line)!=1:
        raise SystemExit(f"expected one root module declaration {line}")
    prefix=prefix.replace(line, f"pub use {module}{alias};")
test_body=body[tests:].replace("    use super::*;","    use super::*;\n    use std::num::NonZeroU32;",1)
lib.write_text(prefix+"pub use core::entities::build::{Build, Equipment, Id, ItemId, LookupError, MonsterId, SkillId, BUILD_VERSION, resolve_name};\npub use core::calculation::refinement::armor_bonus;\n\n"+test_body)
print(json.dumps(manifest,indent=2))
