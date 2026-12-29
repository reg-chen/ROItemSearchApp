"""Independent census of frozen TWRO source fields (no Rust expected values).

The normalized data is a CI reference, not a production catalog. Unresolved
job labels, unknown groups and malformed levels remain visible.
"""
import json
from pathlib import Path
import re
import runpy
import sys

from equipment_fuzz import allowed_jobs, description, LEVEL_FIELD

ROOT = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(ROOT))
import ro_core as core

data = ROOT / "data"
profile = json.loads((Path(__file__).resolve().parent / "data/json/placement_profiles.json").read_text(encoding="utf-8"))
assert set(profile["two_handed_weapon_classes"]) == core.STAGE21_BLOCK_LEFT_WEAPON_TYPES
items = core.parse_lub_file(data / "iteminfo_new.lua", verbose=False)
items = core.parse_lub_file(data / "USER_iteminfo_new.lua", items, "overwrite", verbose=False)
blocks = {}
for filename in ("EquipmentProperties.lua", "USER_EquipmentProperties.lua"):
    blocks.update(core.parse_equipment_blocks((data / filename).read_text(encoding="utf-8-sig"), verbose=False))
jobs = {int(i): row for i, row in runpy.run_path(str(data / "job_dict.py"))["job_dict"].items()
        if int(i) not in (0, 4355)}
slots = {"頭上":10,"頭中":11,"頭下":12,"鎧甲":2,"右手(武器)":4,"投擲物品":110,"左手(盾牌)":3,
         "披肩":5,"鞋子":6,"飾品右":7,"飾品左":8,"影子鎧甲":30,"影子手套":31,"影子盾牌":32,
         "影子鞋子":33,"影子耳環右":34,"影子墬子左":35,"服飾頭上":41,"服飾頭中":42,
         "服飾頭下":43,"服飾斗篷":44,"符文石碑":100,"寵物蛋":101,"技能":102}
prefix = re.compile(r"^\s*(?:要求等級|需求等級|限制等級|裝備等級|BaseLv)\s*[:：]", re.I)
rows = []
for id, info in sorted(items.items()):
    if id not in blocks or id == 0:
        continue
    kind, parts = core.iteminfo_restriction(info)
    levels = [LEVEL_FIELD.fullmatch(line) for line in description(info) if prefix.match(line)]
    minimum = max([1, *(int(m[1]) for m in levels)], default=1) if all(levels) else None
    rows.append(dict(id=id, kind=kind, slots=sorted(slots[p] for p in parts), sockets=info["slot"],
                     jobs=sorted(allowed_jobs(info,jobs)) if kind=="equipment" else None,
                     minimum=minimum))
out = Path(__file__).resolve().parent / "target/reference/placement-source.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(rows, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
print(f"{len(rows)} frozen iteminfo facts with raw equipment programs")
