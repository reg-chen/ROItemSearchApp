"""Regenerate synthetic export fixtures by running only the frozen exporter.

Usage: python rust/generate_roc_reference.py [path to frozen checkout]
No Qt, no Core computation, no real player project. The original method reads
a fresh template and produces a real .roc file; compare decoded JSON, not
insignificant whitespace/object key order.
"""
import ast
import base64
import contextlib
import copy
import csv
import io
import json
from pathlib import Path
import re
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FROZEN = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT
TREE = ast.parse((FROZEN / "ItemSearchApp.py").read_text(encoding="utf-8-sig"))
MAP_NAMES = {
    "equipid_mapping", "status_mapping", "weapon_mapping", "SubWeapon_mapping",
    "SkillOption_mapping", "weapon_class_codes",
}
MAPS = {
    node.targets[0].id: ast.literal_eval(node.value)
    for node in TREE.body
    if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name)
    and node.targets[0].id in MAP_NAMES
}
METHOD = next(node for node in ast.walk(TREE) if isinstance(node, ast.FunctionDef)
              and node.name == "add_effects_from_variables")
JOBS = next(ast.literal_eval(node.value) for node in
            ast.parse((FROZEN / "data/job_dict.py").read_text(encoding="utf-8-sig")).body
            if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name)
            and node.targets[0].id == "job_dict")
SKILLS = {int(row["ID"]): row["Code"].strip()
          for row in csv.DictReader((FROZEN / "data/skillneme.csv").open(encoding="utf-8-sig"))
          if row["ID"].isdigit() and row["Code"].strip()}
TEMPLATE = json.loads((FROZEN / "data/default.txt").read_text(encoding="utf-8"))

def snake(key):
    special = {
        "Use_Skills": "selected_skill_equipment_damage_percent",
        "HP": "hp", "HPPercent": "hp_percent", "SP": "sp", "SPPercent": "sp_percent",
        "HPRegenPercent": "hp_regen_percent", "SPRegenPercent": "sp_regen_percent",
        "SMATK": "smatk", "PATK": "patk", "CRATE": "c_rate",
        "MATK_armor": "armor_matk", "ATK_armor": "armor_atk",
        "MATK_percent": "matk_percent", "ATK_percent": "atk_percent",
        "target_monsterMDamage": "target_monster_matk_percent",
        "target_monsterDamage": "target_monster_atk_percent",
        "Damage_CRI": "critical_damage_percent", "Damage_HIT": "hit_atk_damage_percent",
        "BaseLv": "base_level", "JobLv": "job_level",
    }
    return special.get(key, re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", key).lower())

def run(template, projection):
    values = {}
    for field in MAPS["equipid_mapping"]:
        if snake(field) in projection.get("effects", {}):
            values[field] = projection["effects"][snake(field)]
    for field in MAPS["status_mapping"]:
        if snake(field) in projection.get("status", {}):
            values[field] = projection["status"][snake(field)]
    if "job_id" in projection:
        values["job_idcore"] = JOBS[projection["job_id"]]["id"]
    if "selected_skill_id" in projection:
        values["SkillCode"] = SKILLS[projection["selected_skill_id"]]
    if "weapon_mastery_atk" in projection:
        values["WeaponMasteryATK"] = projection["weapon_mastery_atk"]
    for group, fields in [
        ("main_weapon", {"weapon_weapon_size0": "size_small_percent",
                          "weapon_weapon_size1": "size_middle_percent",
                          "weapon_weapon_size2": "size_large_percent",
                          "weaponR_Level": "level", "weaponGradeR": "grade",
                          "ATK_Mweapon": "atk", "MATK_Mweapon": "matk",
                          "weaponRefineR": "refine", "ammoATK": "ammo_atk"}),
        ("sub_weapon", {"weaponL_Level": "level", "weaponGradeL": "grade",
                         "MATK_MweaponL": "matk", "weaponRefineL": "refine"}),
    ]:
        for var, field in fields.items():
            if field in projection.get(group, {}):
                values[var] = projection[group][field]
    if "class" in projection.get("main_weapon", {}):
        values["weapon_codes"] = MAPS["weapon_class_codes"].get(projection["main_weapon"]["class"], "?")
    if "class" in projection.get("sub_weapon", {}):
        values["Subweapon_codes"] = 0 if projection["sub_weapon"]["class"] == 0 else 2

    with tempfile.TemporaryDirectory() as folder:
        source, dest = Path(folder) / "default.txt", Path(folder) / "export.roc"
        source.write_text(json.dumps(template, ensure_ascii=False), encoding="utf-8")
        class App:
            @staticmethod
            def instance():
                return True
        class FileDialog:
            @staticmethod
            def getSaveFileName(*args):
                return str(dest), ""
        class Host:
            def windowTitle(self):
                return "RO - test"
        class Messages:
            @staticmethod
            def warning(*args):
                raise RuntimeError(args)
            critical = warning
        namespace = {**MAPS, **values, "QApplication": App, "QFileDialog": FileDialog,
                     "QMessageBox": Messages, "tr": lambda key, **kwargs: key}
        exec(compile(ast.Module(body=[METHOD], type_ignores=[]), str(FROZEN / "ItemSearchApp.py"), "exec"), namespace)
        with contextlib.redirect_stdout(io.StringIO()):
            namespace["add_effects_from_variables"](Host(), str(source), MAPS["equipid_mapping"], MAPS["status_mapping"])
        return json.loads(base64.b64decode(dest.read_text(encoding="utf-8"), validate=True))

full = {
    "effects": {snake(k): (i + 1) * (-1 if i % 3 == 0 else 1) + 0.25
                for i, k in enumerate(MAPS["equipid_mapping"])},
    "status": {snake(k): i + 1 for i, k in enumerate(MAPS["status_mapping"]) if k != "job_idcore"},
    "job_id": 4252, "selected_skill_id": 1, "weapon_mastery_atk": 145,
    "main_weapon": {"class": 11, "size_small_percent": 100, "size_middle_percent": 100,
                    "size_large_percent": 75, "level": 5, "grade": 4, "atk": 321,
                    "matk": 128, "refine": 15, "ammo_atk": 70},
    "sub_weapon": {"class": 1, "level": 4, "grade": 0, "matk": 12, "refine": 9},
}
rich = copy.deepcopy(TEMPLATE)
rich["未知欄位"] = {"測試": [1, None, "原封不動"]}
rich["Equip"][0]["effectlist"] = [{"EffectNumber": 9, "EffectType": {"id": "existing"}, "Enable": False}]
rich["Equip"].append({"unknown_equip": "不動"})
rich["Weapon"]["type"]["keep"] = True
rich["SubWeapon"]["type"]["keep"] = 99
sparse = {"Equip": [{"effectlist": []}], "Weapon": {"keep": True},
          "SubWeapon": {"keep": True}, "Status": {}, "Skill": {"preserve": True}}
cases = [
    ("full_template", rich, full),
    ("sparse_nested_paths", sparse, {**full, "main_weapon": {**full["main_weapon"], "class": 999},
                                    "sub_weapon": {"class": 0, "level": 3, "grade": 2, "matk": 0}}),
    ("partial_projection", TEMPLATE, {"effects": {"hp": 82, "sp": 0, "equip_agi": 0.0}, "selected_skill_id": 1,
                                      "main_weapon": {"class": 0}, "sub_weapon": {"class": 0}}),
    ("optional_sections_absent", {"Equip": [{"effectlist": []}], "SkillOption": None},
     {"effects": {"critical_damage_percent": -7}, "weapon_mastery_atk": 15, "selected_skill_id": 1}),
]
payload = [{"name": name, "template": template, "projection": projection,
            "expected": run(template, projection)} for name, template, projection in cases]
(ROOT / "rust/fixtures/roc_reference.json").write_text(
    json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
(ROOT / "rust/data/json/roc_job_codes.json").write_text(
    json.dumps([{"id": key, "roc_code": value["id"]} for key, value in sorted(JOBS.items())], indent=2) + "\n",
    encoding="utf-8")
