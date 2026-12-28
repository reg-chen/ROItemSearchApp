"""Generate a fixed skill allocation oracle from the frozen desktop methods.

The Qt window is not started: extract the original methods unchanged and stub
only presentation callbacks. This development-only generator is deliberately
not run for each Rust commit; the small checked-in fixture is replayed normally.
"""
import ast
import hashlib
import json
import runpy
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

root = Path(sys.argv[1]).resolve()
frozen_sha = "699d06cb35eac5f1b1651f56493b8877d01a3273"
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == frozen_sha
sys.path.insert(0, str(root))
import ro_core as core
import skill_client_data as client

jobs = runpy.run_path(str(root / "data/job_dict.py"))["job_dict"]
trees, positions = client.load_client_skill_sources(
    root / "data", jobs, core.stage19_parse_skill_treeview_text
)
code_to_id, _, _ = core.stage19_load_skill_csv_maps(root / "data")
methods = {
    "setup_point_system", "recalc_region_used", "get_all_prerequisites",
    "increase_skill", "cascade_invalidate", "decrease_skill",
}
path = root / "skill_tree.py"
module = ast.parse(path.read_text(encoding="utf-8-sig"))
window = next(c for c in module.body if isinstance(c, ast.ClassDef) and c.name == "SkillTreeWindow")
definitions = [n for n in window.body if isinstance(n, ast.FunctionDef) and n.name in methods]
assert {n.name for n in definitions} == methods
namespace = {
    "job_dict": jobs, "treeview_positions": positions,
    "split_job_chain_to_groups": core.stage19_split_job_chain_to_groups,
}
exec(compile(ast.Module(body=definitions, type_ignores=[]), str(path), "exec"), namespace)
Window = type("Window", (), {name: namespace[name] for name in methods})

def positive(levels):
    return sorted([code_to_id[code], level] for code, level in levels.items() if level > 0)

result = {}
for job, entry in jobs.items():
    name = entry["id_jobneme"]
    if not name:
        continue
    rows = core.stage19_build_job_skill_map(name, trees)
    if not rows:
        continue
    # Use exactly the desktop skill map and initial zero-level state.
    w = Window()
    w.current_skill_map_job = rows
    w.current_levels = dict.fromkeys(rows, 0)
    w.tree_widget = SimpleNamespace(refresh_levels=lambda *_: None)
    w.update_points_label = lambda: None
    w.dependents = {code: [] for code in rows}
    for code, row in rows.items():
        for req in row.get("Requires", []):
            if req["Name"] in w.dependents:
                w.dependents[req["Name"]].append(code)
    w.setup_point_system(name, core.stage19_get_job_chain(name, jobs))
    outputs = []
    for code in rows:
        w.current_levels = dict.fromkeys(rows, 0)
        w.recalc_region_used()
        w.increase_skill(code)
        increased = positive(w.current_levels)
        w.decrease_skill(code)
        outputs.append({"id": code_to_id[code], "increase": increased,
                        "decrease": positive(w.current_levels)})
    result[str(job)] = {
        "ceilings": w.region_points_max,
        "regions": sorted([code_to_id[code], region] for code, region in w.skill_region.items()),
        "edits": outputs,
    }
sources = ["skill_tree.py", "ro_core.py", "skill_client_data.py", "rune_data.py",
           "data/job_dict.py", "data/skillneme.csv", "data/skilltreeview.lub", "data/SkillInfoList.lub"]
output = {
    "schema_version": 1, "frozen_sha": frozen_sha,
    "sources": {name: hashlib.sha256((root / name).read_bytes()).hexdigest() for name in sources},
    "jobs": result,
}
target = Path(__file__).resolve().parent / "fixtures" / "skill_allocation.json"
target.write_text(json.dumps(output, separators=(",", ":"), sort_keys=True) + "\n", encoding="utf-8")
print(f"{len(result)} jobs, {sum(len(j['edits']) for j in result.values())} initial edits and reversals")
