"""Use only frozen, offline monster data and explicit boundary cases."""
import json
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core

data = root / "data"
cases = [
    {"id": 0, "monsterId": "123", "dbname": "測試", "level": 103, "str": 23,
     "vit": 39, "int": 29, "luk": 15, "element": "火屬性 3", "size": "中型",
     "race": "惡魔", "type": "MVP", "attackRange": "32.536 - 48,488",
     "magicAttackRange": {"maximum": "1,235"}, "def": 55, "mDef": 101,
     "res": 31, "mRes": 66},
    {"monster_id": 9, "element": "Shadow 2", "elementLevel": 4,
     "level": 1, "size": 2, "race": "Demi-Human", "type": "Guardian"},
    {"id": 33, "stats": {"element": 85, "level": 111, "vit": 27, "int": 19,
                         "attack": {"maximum": 509}, "magicAttack": "99～222",
                         "defense": 61, "magicDefense": 18, "scale": 2,
                         "race": 7, "class": 1, "mres": 33}},
    {},
]
cases.extend({"stats": {"element": code}} for code in range(-1, 121))
for path in sorted((data / "monster").glob("*.json")):
    row = json.loads(path.read_text(encoding="utf-8-sig"))
    if isinstance(row, dict):
        cases.append(row)

output = {
    "presets": core.stage18_load_monster_presets(data),
    "cases": [
        [case, core.stage18_is_current_monster_payload(case), core.stage18_parse_monster_payload(case)]
        for case in cases
    ],
}
path = Path(__file__).resolve().parent / "target" / "reference" / "monsters.json"
path.parent.mkdir(parents=True, exist_ok=True)
path.write_text(json.dumps(output, ensure_ascii=False), encoding="utf-8")
