"""Small fixed Python oracle for the typed special-occurrence facade.

Source-confirmed historical tuples come from the frozen evidence ledger.
No anonymous input is rewritten; these are independent synthetic probes.
"""
import json
import subprocess
import sys
from pathlib import Path

from attack_reference import capture
from damage_reference import capture as capture_damage
from real_build_reference import BASELINE, Oracle, PARTS, PET_GRADES

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == BASELINE
oracle = Oracle(root)
core = oracle.core
stats = ("STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT")
parts = {v: k for k, v in PARTS.items()}
base = [20, 90, 100, 120, 110, 1, 0, 0, 0, 100, 30, 0]
target = {"race": 6, "class": 1, "size": 2, "element": 3, "element_level": 2,
          "def": 287, "defc": 52, "mdef": 133, "mdefc": 31, "res": 112, "mres": 97, "luk": 33}
pet_grades = {v: k for k, v in PET_GRADES.items()}
ledger = {r["ledger_id"]: r for r in json.loads((here / "data/json/legacy_confirmed_attachments.json").read_text(encoding="utf-8"))["records"]}
def confirmation(id):
    r = ledger[id]
    return {"slot": r["slot"], "socket": r["socket"], "host": r["host_id"], "item": r["item_id"],
            "ledger_id": id, "program_status": r["program_status"], "source": "user_confirmed_legacy"}

cases = [
    dict(name=f"pet-{pet}-{grade}", equipment=[], details={"pet": {"item": pet, "intimacy": grade}})
    for pet, grade in [(9001, 0), (9001, 2), (9001, 3), (9001, 4), (9119, 4), (9134, 4), (9193, 4)]
]
cases.extend([
    dict(name="hostless-anniversary-combo", equipment=[], details={"slot_enchants": [
        {"slot": 44, "socket": 0, "item": 300713}, {"slot": 44, "socket": 1, "item": 313524}]}),
    dict(name="confirmed-exact-hat", equipment=[[10, 19482, 9, 0]], details={
        "confirmed_legacy_attachments": [confirmation("M027"), confirmation("M028")]}),
    dict(name="confirmed-missing-program", equipment=[[44, 480279, 0, 0]], details={
        "confirmed_legacy_attachments": [confirmation("M053")]}),
])
delay_lua = (root / "data/skilldelaylist.lua").read_text(encoding="utf-8-sig")
for case in cases:
    case.update(job=4255, learned=[], skill=14, level=5, base=base, base_level=260,
                job_level=55, hp=72000, sp=2000, target=target)
    old = dict(zip(stats,base))
    old.update(JOB=case["job"], BaseLv=260, JobLv=55, MHP=72000, MSP=2000,
               **{k:v for k,v in target.items() if k not in ("element_level","luk")})
    old.update(element_lv=target["element_level"], monster_luk=target["luk"])
    item_name = lambda id: oracle.runtime.data.parsed_items[id]["name"]
    for slot, id, refine, grade in case["equipment"]:
        part = parts[slot]
        old[part+"_equip"] = item_name(id)
        old[part] = refine
        old[part+"_階級"] = "NDCBA"[grade]
    details = case["details"]
    if "pet" in details:
        pet = details["pet"]
        old["寵物蛋_equip"] = item_name(pet["item"])
        old["寵物蛋_階級"] = pet_grades[pet["intimacy"]]
    for attachment in details.get("slot_enchants", []) + details.get("confirmed_legacy_attachments", []):
        old[parts[attachment["slot"]] + "_card" + str(attachment["socket"] + 1)] = item_name(attachment["item"])
    old["_roitemsearch_combat"] = {"skill_id":14,"skill_level":5}
    with capture(core) as attack, capture_damage(core) as damage:
        result = oracle.snapshot(old)
    assert result["outcome"] == "calculated" and len(attack) == 1, (case["name"],result.get("outcome"))
    assert len(damage) == len(result["damage"]["raw_segments"])
    row = core.stage17_get_skill_row(root/"data",14)
    timing = core.stage24_calculate_skill_timing_from_effects(
        skill_name=row["Name"], skill_code=row["Code"], skill_level=5, lua_text=delay_lua,
        effect_dict={(name,unit): [(v,"") for v in vs] for name,unit,vs in result["numeric_effects"]},
        total_dex=result["stats"]["stats"]["DEX"]["total"], total_int=result["stats"]["stats"]["INT"]["total"])
    case["expected"] = dict(attack=attack[0]["expected"], inputs=attack[0]["inputs"],
                            segments=[s["expected"] for s in damage],
                            segment_inputs=[s["skill"] for s in damage],
                            total_min=result["damage"]["total_damage_min"],total=result["damage"]["total_damage"],
                            timing=timing, combos=result["active_combos"],
                            hp=result["status"]["hpsp"]["mhp"],sp=result["status"]["hpsp"]["msp"])
    print(case["name"], "combos", case["expected"]["combos"])
out = here/"fixtures/special_inputs.json"
out.write_text(json.dumps(dict(schema_version=1,frozen_sha=BASELINE,cases=cases),
                           separators=(",",":"),sort_keys=True,ensure_ascii=False)+"\n",encoding="utf-8")
print(len(cases),"frozen special-input cases")
