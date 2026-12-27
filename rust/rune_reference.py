"""Independent frozen rune maximum and Lua trace reference."""
import json
from pathlib import Path
import sys
from equipment_fuzz import Oracle

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
from rune_data import load_rune_items

limits = {i: row["rune_max_groups"] for i, row in load_rune_items(root / "data").items()}
oracle = Oracle(root)
cases = []
for item in (1260000, 1260007):
    for groups in range(limits[item] + 1):
        for refine in (0, 12, 15):
            case = dict(equipment=[dict(slot=100, item=item, refine=refine, grade=groups,
                                       cards=[], enchants=[])],
                        get_values={11:275,12:60,19:4255,263:groups,264:refine},
                        variables={},enabled_skills={},used_skills=[],pure_jobs=[])
            expected = oracle.run(case)["effects"][0]
            cases.append(dict(item=item,groups=groups,refine=refine,fallback=False,steps=expected["steps"]))
# Simulate missing group metadata; the original UI's explicit 6 fallback
# permits this selection, and the frozen formula still consumes get(263/264).
case = dict(equipment=[dict(slot=100,item=1260000,refine=12,grade=6,cards=[],enchants=[])],
            get_values={11:275,12:60,19:4255,263:6,264:12},
            variables={},enabled_skills={},used_skills=[],pure_jobs=[])
cases.append(dict(item=1260000,groups=6,refine=12,fallback=True,steps=oracle.run(case)["effects"][0]["steps"]))
out = Path(__file__).resolve().parent / "target/reference/runes.json"
out.parent.mkdir(parents=True,exist_ok=True)
out.write_text(json.dumps(dict(limits=limits,cases=cases),ensure_ascii=False),encoding="utf-8")
print(f"{len(limits)} rune group limits, {len(cases)} rune formula traces")
