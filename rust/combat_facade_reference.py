"""Fixed end-to-end synthetic CharacterBuild combat cases and delay census.

Only run to create/review a new fixture from the pinned Python baseline.
Normal CI uses the committed oracle, never regenerates it or adjusts outcomes.
"""
import csv
import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from attack_reference import capture
from damage_reference import capture as capture_damage
from real_build_reference import BASELINE, Oracle, PARTS

root = Path(sys.argv[1]).resolve()
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == BASELINE
oracle = Oracle(root)
core = oracle.core
stats = ("STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT")
base = [20, 90, 100, 120, 110, 1, 0, 0, 0, 100, 30, 0]
parts = {v: k for k, v in PARTS.items()}
target = {"race": 6, "class": 1, "size": 2, "element": 3, "element_level": 2,
          "def": 287, "defc": 52, "mdef": 133, "mdefc": 31, "res": 112, "mres": 97, "luk": 33}
delay_lua = (root / "data/skilldelaylist.lua").read_text(encoding="utf-8-sig")
with (root / "data/skillneme.csv").open(encoding="utf-8-sig", newline="") as fp:
    labels = defaultdict(set)
    for row in csv.DictReader(fp):
        if row["ID"].strip().isdigit() and int(row["ID"]) > 0 and row["Code"].strip():
            labels[row["Code"].strip()].add(int(row["ID"]))
codes = sorted(set(re.findall(r"\[\s*SKID\.([A-Za-z_][A-Za-z0-9_]*)\s*\]", delay_lua)))
fields = ("SkillCastFixedDelay", "SkillCastStatDelay", "SkillGlobalPostDelay", "SkillSinglePostDelay")
delays, unresolved = {}, []
for code in codes:
    if len(labels[code]) != 1:
        unresolved.append(code)
        continue
    skill_id, = labels[code]
    assert skill_id not in delays, (code, skill_id)
    block = core.stage24_find_skill_delay_block(delay_lua, code)
    delays[skill_id] = [core.stage24_parse_skill_delay_array(block, field) for field in fields]

cases = [
    dict(name="magic-split", job=4255, equipment=[[4, 550089, 14, 4]], learned=[[14, 5]], skill=14, level=5),
    dict(name="magic-override", job=4255, equipment=[[4, 550089, 14, 4]], learned=[], skill=5215, level=5,
         formula="floor(MHP_NOW/100)+total_INT*3", element=7, hp_percent=59, special={"lex_aeterna": True}),
    dict(name="physical-weight", job=4252, equipment=[[4, 1202, 7, 0]], learned=[], skill=5211, level=5,
         weights={"weapon": 450}, multiplier=83, betel=17),
    dict(name="hp-sp", job=4252, equipment=[], learned=[], skill=2008, level=10, hp_percent=42, sp_percent=63),
    dict(name="magic-combo-timing", job=4255, equipment=[[4, 550089, 14, 4]], learned=[], skill=5235, level=5,
         notes=[[10, "SubSFCTEquipAmount(0, 100, 0)\nSubSFCTEquipPermill(500, 0)\nSubSpellDelay(40)\nSubSkillDelay(5235,1000)"],
                [11, "SubSFCTEquipAmount(0, 200, 0)\nSubSFCTEquipPermill(300, 0)\nSubSpellCastTime(25)\nSubSpecificSpellCastTime(5235,15)"]]),
    dict(name="shield", job=4253, equipment=[[3, 460020, 9, 0]], learned=[], skill=5256, level=5,
         weights={"shield": 350}),
]
for case in cases:
    case.update(base=base, base_level=260, job_level=55, hp=72000, sp=2000, target=target)
    old = dict(zip(stats, base))
    old.update(JOB=case["job"], BaseLv=case["base_level"], JobLv=case["job_level"],
               MHP=case["hp"], MSP=case["sp"], **{k: v for k, v in target.items() if k not in ("element_level", "luk")})
    old.update(element_lv=target["element_level"], monster_luk=target["luk"])
    for slot, item, refine, grade in case["equipment"]:
        part = parts[slot]
        old[part + "_equip"] = oracle.runtime.data.parsed_items[item]["name"]
        old[part] = refine
        old[part + "_階級"] = "NDCBA"[grade]
    if case["learned"]:
        old["技能_note"] = "\n".join(f"EnableSkill({id}, {level})" for id, level in case["learned"])
    for slot, script in case.get("notes", []):
        old[parts[slot] + "_note"] = script
    combat = dict(skill_id=case["skill"], skill_level=case["level"],
                  hp_percent=case.get("hp_percent", 100), sp_percent=case.get("sp_percent", 100),
                  skill_weights=case.get("weights", {}), special=case.get("special", {}),
                  damage_multiplier_percent=case.get("multiplier", 100),
                  betelgeuse_reduction_percent=case.get("betel", 0))
    if "formula" in case:
        combat["formula_override"] = case["formula"]
    if "element" in case:
        combat["attack_element"] = case["element"]
    old["_roitemsearch_combat"] = combat
    with capture(core) as attack, capture_damage(core) as damage:
        result = oracle.snapshot(old)
    assert result["outcome"] == "calculated" and len(attack) == 1, case["name"]
    assert len(damage) == len(result["damage"]["raw_segments"]), case["name"]
    skill_row = core.stage17_get_skill_row(root / "data", case["skill"])
    timing = core.stage24_calculate_skill_timing_from_effects(
        skill_name=skill_row["Name"], skill_code=skill_row["Code"], skill_level=case["level"],
        lua_text=delay_lua, effect_dict={(name, unit): [(v, "") for v in vs]
                                        for name, unit, vs in result["numeric_effects"]},
        total_dex=result["stats"]["stats"]["DEX"]["total"],
        total_int=result["stats"]["stats"]["INT"]["total"])
    # Save the full unmodified stage projections, including every rounding lane.
    case["expected"] = dict(attack=attack[0]["expected"],
                            inputs=attack[0]["inputs"],
                            segments=[s["expected"] for s in damage],
                            segment_inputs=[s["skill"] for s in damage],
                            total_min=result["damage"]["total_damage_min"],
                            total=result["damage"]["total_damage"],
                            timing=timing)
    print(case["name"], len(damage), "segments", "timing", timing["available"])
out = Path(__file__).resolve().parent / "fixtures" / "combat_facade.json"
out.write_text(json.dumps(dict(schema_version=1, frozen_sha=BASELINE, cases=cases,
                              delays=delays, unresolved=unresolved),
                          separators=(",", ":"), sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
print(len(delays), "resolved delay rows;", len(unresolved), "unresolved codes")
