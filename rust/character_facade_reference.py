"""Fixed independent frozen CharacterBuild -> effect/status projections.

These are deliberately synthetic, legal builds expressed in both interfaces.
Real anonymous legacy projects remain untouched and must use the formal
adapter; these test cases do not substitute for that acceptance test.
"""
import json
import subprocess
import sys
from pathlib import Path

from real_build_reference import BASELINE, Oracle, PARTS

root = Path(sys.argv[1]).resolve()
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == BASELINE
oracle = Oracle(root)
stats = ("STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT")
parts = {v: k for k, v in PARTS.items()}
base = [20, 90, 100, 120, 110, 1, 0, 0, 0, 100, 30, 0]
cases = [
    {"job": 4255, "equipment": [], "skills": []},
    {"job": 4255, "equipment": [[4, 550089, 14, 4]], "skills": []},
    {"job": 4255, "equipment": [[3, 460020, 0, 0], [4, 1202, 0, 0]], "skills": []},
    {"job": 4255, "equipment": [[4, 1202, 0, 0]], "skills": [[14, 5]]},
    {"job": 4257, "equipment": [], "skills": [[43, 5]]},
    {"job": 4307, "equipment": [], "skills": []},
]
for case in cases:
    case.update(base=base, base_level=260, job_level=55, hp=72000, sp=2000)
    old = dict(zip(stats, base))
    old.update(JOB=case["job"], BaseLv=case["base_level"], JobLv=case["job_level"],
               MHP=case["hp"], MSP=case["sp"])
    for slot, item, refine, grade in case["equipment"]:
        part = parts[slot]
        old[part + "_equip"] = oracle.runtime.data.parsed_items[item]["name"]
        old[part] = refine
        old[part + "_階級"] = "NDCBA"[grade]
    if case["skills"]:
        old["技能_note"] = "\n".join(f"EnableSkill({id}, {level})" for id, level in case["skills"])
    result = oracle.snapshot(old)
    assert result["outcome"] == "no_damage", result["outcome"]
    status = result["status"]
    case["expected"] = {
        "stats": {key: [result["stats"]["stats"][stat][key] for stat in stats]
                  for key in ("base", "job", "equip", "base_equip", "total")},
        "hp": status["hpsp"]["mhp"], "sp": status["hpsp"]["msp"],
        "hp_current": status["hpsp"]["mhp_now"], "sp_current": status["hpsp"]["msp_now"],
        "aspd": status["aspd"]["value"], "aps": status["aspd"]["attacks_per_second"],
        "no_cast": status["no_cast"]["score"],
    }
target = Path(__file__).resolve().parent / "fixtures" / "character_facade.json"
target.write_text(json.dumps({"schema_version": 1, "frozen_sha": BASELINE, "cases": cases},
                             separators=(",", ":"), sort_keys=True) + "\n", encoding="utf-8")
print(f"{len(cases)} fixed frozen CharacterBuild effect/status cases")
