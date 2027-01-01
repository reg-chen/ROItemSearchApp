"""Derive the fixed incoming-defense oracle from cached full Python snapshots.

No equipment evaluation is performed here. The frozen pure defense function
receives the already-captured numeric effects, stats, armor and target inputs.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1]).resolve()
cache = Path(sys.argv[2])
destination = Path(sys.argv[3])
baseline = "699d06cb35eac5f1b1651f56493b8877d01a3273"
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == baseline
sys.path.insert(0, str(root))
import ro_core

payload = json.loads(cache.read_text(encoding="utf-8"))
assert payload["baseline"] == baseline and len(payload["cases"]) == 55
fixtures = Path(__file__).resolve().parent / "fixtures" / "real_builds"
rows = []
for row in payload["cases"]:
    if row["outcome"] != "calculated":
        continue
    source = json.loads((fixtures / row["case"]).read_text(encoding="utf-8"))
    effects = {(name, unit): [(v, "") for v in vals] for name, unit, vals in row["numeric_effects"]}
    stats = row["stats"]["stats"]
    t = row["attack_base_projection"]["inputs"]["target"]
    expected = ro_core.calculate_character_defense_profile(
        effect_dict=effects, base_level=row["stats"]["BaseLv"],
        total_agi=stats["AGI"]["total"], total_vit=stats["VIT"]["total"],
        total_dex=stats["DEX"]["total"], total_int=stats["INT"]["total"],
        total_sta=stats["STA"]["total"], total_wis=stats["WIS"]["total"],
        armor_def=row["armor_bonus"]["DEF"], armor_res=row["armor_bonus"]["RES"],
        target_size=t["size"], target_element=t["element"], target_race=t["race"], target_class=t["class"],
        monster_attack_element=source.get("_roitemsearch_combat", {}).get("monster_attack_element", 0),
    )
    # effect_profile is the redundant full localized display map. Every numeric
    # defense stage consumed by the Desktop is included in the typed result.
    del expected["effect_profile"]
    rows.append({"case": row["case"], "expected": expected})
assert len(rows) == 40
output = {"baseline": baseline, "source_sha256": hashlib.sha256(
    subprocess.check_output(["git", "-C", str(root), "show", "HEAD:ro_core.py"])).hexdigest(),
    "cases": rows}
encoded = (json.dumps(output, sort_keys=True, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n").encode("utf-8")
if sys.argv[4:] == ["--check"]:
    if destination.read_bytes() != encoded:
        raise ValueError("incoming-defense oracle changed")
elif not sys.argv[4:]:
    destination.write_bytes(encoded)
else:
    raise ValueError("expected optional --check")
print(f"{len(rows)} incoming-defense profiles from cached frozen results")
