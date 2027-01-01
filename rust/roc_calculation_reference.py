"""Fixed real-build ROC oracle from already-cached frozen Python calculations.

Execute the original desktop's exact ROC global assignments and exporter AST,
not the Qt application, character evaluation or any Rust formula. Inputs
are the stable anonymous snapshots already produced by real_build_reference.
"""
import ast
import base64
import contextlib
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace

root = Path(sys.argv[1]).resolve()
cache = Path(sys.argv[2])
destination = Path(sys.argv[3])
baseline = "699d06cb35eac5f1b1651f56493b8877d01a3273"
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == baseline
source = subprocess.check_output(["git", "-C", str(root), "show", "HEAD:ItemSearchApp.py"])
subprocess.run(["git", "-C", str(root), "diff", "--quiet", "HEAD", "--", "ro_core.py", "data/default.txt", "data/job_dict.py"], check=True)
assert sys.version_info[:2] == (3, 12)
tree = ast.parse(source.decode("utf-8-sig"))
names = {"equipid_mapping", "status_mapping", "weapon_mapping", "SubWeapon_mapping",
         "SkillOption_mapping", "weapon_class_codes"}
maps = {n.targets[0].id: ast.literal_eval(n.value) for n in tree.body
        if isinstance(n, ast.Assign) and isinstance(n.targets[0], ast.Name) and n.targets[0].id in names}
assert set(maps) == names
method = next(n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef) and n.name == "add_effects_from_variables")
calc = next(n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef) and n.name == "replace_custom_calc_content")

def global_assignment(n):
    if not isinstance(n, ast.Assign) or len(n.targets) != 1:
        return None
    t = n.targets[0]
    if isinstance(t, ast.Subscript) and isinstance(t.value, ast.Call) and isinstance(t.value.func, ast.Name) and t.value.func.id == "globals" and isinstance(t.slice, ast.Constant):
        return t.slice.value

assignments = {}
for n in ast.walk(calc):
    if (key := global_assignment(n)) is not None:
        if key in assignments:
            # Only relevant assignments below must have an unambiguous source.
            assignments[key] = None
        else:
            assignments[key] = n
variables = set().union(*(maps[k] for k in names if k != "weapon_class_codes"))
stat_names = ["STR","AGI","VIT","INT","DEX","LUK","POW","STA","WIS","SPL","CON","CRT"]
stat_variables = {f"{p}_{s}" for p in ("base", "equip") for s in stat_names}
# These were already computed by the frozen original character/damage Core.
provided = stat_variables | {"BaseLv", "JobLv", "job_idcore"}
assignments_needed = variables - provided | {"SkillCode"}
assert all(assignments.get(k) is not None for k in assignments_needed), sorted(k for k in assignments_needed if assignments.get(k) is None)
assign_code = compile(ast.Module(body=[assignments[k] for k in sorted(assignments_needed)], type_ignores=[]), "frozen_roc_globals", "exec")
export_code = compile(ast.Module(body=[method], type_ignores=[]), "frozen_roc_export", "exec")

sys.path.insert(0, str(root))
import ro_core as core
jobs = next(ast.literal_eval(n.value) for n in ast.parse((root / "data/job_dict.py").read_text(encoding="utf-8-sig")).body
            if isinstance(n, ast.Assign) and isinstance(n.targets[0], ast.Name) and n.targets[0].id == "job_dict")
template_path = root / "data/default.txt"

class App:
    @staticmethod
    def instance():
        return True
class Messages:
    @staticmethod
    def warning(*args):
        raise RuntimeError(args)
    critical = warning

payload = json.loads(cache.read_text(encoding="utf-8"))
assert payload["baseline"] == baseline and len(payload["cases"]) == 55
cases = []
for row in payload["cases"]:
    if row["outcome"] != "calculated":
        continue
    stats, inputs, skill = row["stats"], row["attack_base_projection"]["inputs"], row["damage"]["skill"]
    right, left, target = inputs["right"], inputs["left"], inputs["target"]
    effects = {(name, unit): [(v, "") for v in vs] for name, unit, vs in row["numeric_effects"]}
    attrs = core.build_damage_effect_profile(effects)["legacy_attributes"]
    namespace = {**maps, "BaseLv": stats["BaseLv"], "JobLv": stats["JobLv"],
                 "job_idcore": jobs[stats["JOB"]]["id"], "effect_dict": effects,
                 "get_effect_multiplier": lambda category, index: attrs.get(f"{category}_{index}", 0),
                 "get_size_penalty": core.stage17_get_size_penalty,
                 "weapon_class": right["class"], "Subweapon_class": left["class"],
                 "target_size": target["size"], "target_element": target["element"],
                 "target_race": target["race"], "target_class": target["class"],
                 "User_attack_element": inputs["attack_element"],
                 "selected_skill_name": skill["name"], "skill_row": {"Code": skill["code"]},
                 "QApplication": App, "QMessageBox": Messages, "tr": lambda key, **kwargs: key}
    for stat in stat_names:
        for prefix in ("base","equip"):
            namespace[f"{prefix}_{stat}"] = stats["stats"][stat][prefix]
    for key in ("atk","matk","level"):
        namespace[f"global_weapon_{key}_map"] = {4:right[key], 3:left[key]}
    # Present the original frozen inputs to the two widget accessors; the
    # assignments' conversions still run unchanged.
    def weapon_controls(w):
        return {"refine": SimpleNamespace(text=lambda: str(w["refine"])),
                "grade": SimpleNamespace(currentIndex=lambda: w["grade"])}
    host = SimpleNamespace(windowTitle=lambda: "RO - fixture",
                           refine_inputs_ui={"右手(武器)":weapon_controls(right),
                                             "左手(盾牌)":weapon_controls(left)})
    namespace["self"] = host
    exec(assign_code, namespace)
    with tempfile.TemporaryDirectory() as folder:
        dest = Path(folder) / "export.roc"
        namespace["QFileDialog"] = SimpleNamespace(getSaveFileName=lambda *args: (str(dest), ""))
        exec(export_code, namespace)
        with contextlib.redirect_stdout(io.StringIO()):
            namespace["add_effects_from_variables"](host, str(template_path), maps["equipid_mapping"], maps["status_mapping"])
        result = json.loads(base64.b64decode(dest.read_text(encoding="utf-8"), validate=True))
    cases.append({"case": row["case"], "expected": result})
assert len(cases) == 40
result = {"baseline": baseline, "source_sha256": hashlib.sha256(source).hexdigest(), "cases": cases}
encoded = (json.dumps(result, sort_keys=True, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n").encode("utf-8")
if sys.argv[4:] == ["--check"]:
    assert destination.read_bytes() == encoded, "frozen real ROC oracle differs"
elif not sys.argv[4:]:
    destination.write_bytes(encoded)
else:
    raise ValueError("expected optional --check")
print(f"{len(cases)} real ROC exports from cached frozen results")
