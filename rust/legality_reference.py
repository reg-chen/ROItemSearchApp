"""Frozen, independent iteminfo/occupation/card placement evidence for fixed IDs.

No production loader depends on Python. The Rust test's explicit sample
catalog is deliberately not passed through the oracle or generated from its
answers. Full source-to-catalog registration is a separate integration step.
"""
import json
import re
import sys
from pathlib import Path

from equipment_fuzz import allowed_jobs, description, LEVEL_FIELD

ROOT = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(ROOT))
import ro_core as core

runtime = core.build_production_core_runtime(ROOT / "data")
items = runtime.data.parsed_items
jobs = {j: runtime.data.job_dict[j] for j in (4253, 4255, 4307)}
parts = {2: "鎧甲", 3: "左手(盾牌)", 4: "右手(武器)", 5: "披肩", 10: "頭上",
         11: "頭中", 33: "影子鞋子", 34: "影子耳環右"}
hosts = {460020: 3, 520002: 4, 24121: 33, 24124: 34, 410211: 11}
levels = [1, 99, 100, 149, 150, 159, 160, 275]

equipment = []
for item, home in hosts.items():
    info = items[item]
    assert core.iteminfo_restriction(info)[0] == "equipment"
    allowed = allowed_jobs(info, jobs)
    minimum = max((int(match[1]) for line in description(info)
                   if (match := LEVEL_FIELD.fullmatch(line))), default=0)
    assert not core.iteminfo_slot_error(info, parts[home], strict=True)
    for slot, part in parts.items():
        # Python's generic left-hand weapon allowance does not establish the
        # player's dual-wield ability. Do not use it as a legality oracle.
        if item == 520002 and slot == 3:
            continue
        for job in jobs:
            for level in levels:
                equipment.append(dict(id=item, slot=slot, job=job, level=level,
                    allowed=job in allowed and level >= minimum
                    and not core.iteminfo_slot_error(info, part, strict=True)))
cards = []
for host, slot in hosts.items():
    for socket in range(4):
        for card in (4058, 4005, 4001):
            info = items[card]
            assert core.iteminfo_restriction(info)[0] == "card"
            cards.append(dict(host=host, slot=slot, socket=socket, card=card,
                              allowed=socket < items[host]["slot"]
                              and not core.iteminfo_slot_error(info, parts[slot], "卡片1",
                                  strict=True, equipped_item=items[host])))
# Verify exact host/socket evidence for the known ambiguous name without
# searching arbitrary effect text or guessing from the display name.
db = (ROOT / "data/ItemDBNameTbl.lua").read_text(encoding="utf-8-sig")
routes = (ROOT / "data/EnchantList.lua").read_text(encoding="utf-8-sig")
assert re.search(r'\["Mad_Bunny_K_LT"\]\s*=\s*460020\b', db)
assert re.search(r'\["Mad_Bunny_Enchant_1_3"\]\s*=\s*310853\b', db)
assert 'Table[15]:AddTargetItem("Mad_Bunny_K_LT")' in routes
assert 'Table[15].Slot[3]:AddUpgradeEnchant("Mad_Bunny_Enchant_1_2", "Mad_Bunny_Enchant_1_3",' in routes
assert items[460020]["slot"] == 1
assert items[310853]["base_name"] == items[4950]["base_name"]
out = Path(__file__).resolve().parent / "target/reference/legality.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(dict(equipment=equipment, cards=cards)), encoding="utf-8")
print(f"{len(equipment)} equipment candidates, {len(cards)} card placements; verified frozen enchant route")
