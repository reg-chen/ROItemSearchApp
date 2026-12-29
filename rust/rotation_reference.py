"""Fixed frozen rotation oracle: execute only pure AST definitions, no Qt.
The real-project rows reuse cached equipment/damage snapshots; only the pure
timing function and scheduler run. Never modify the original oracle.
"""
import ast
from dataclasses import dataclass, asdict
from math import isfinite
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from typing import List, Sequence

root = Path(sys.argv[1]).resolve()
cache = Path(sys.argv[2])
destination = Path(sys.argv[3])
baseline = "699d06cb35eac5f1b1651f56493b8877d01a3273"
assert subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() == baseline
source = subprocess.check_output(["git", "-C", str(root), "show", "HEAD:ItemSearchApp.py"])
subprocess.run(["git", "-C", str(root), "diff", "--quiet", "HEAD", "--", "ro_core.py", "data/skilldelaylist.lua"], check=True)
assert sys.version_info[:2] == (3, 12), "frozen reference CI uses Python 3.12 float sum"
tree = ast.parse(source.decode("utf-8-sig"))
names = {"RotationSkill", "CastEvent", "SkillSummary", "RotationResult", "_rotation_result",
         "_rotation_manual_ready", "_rotation_fire", "_rotation_policy", "_rotation_optimize", "simulate_rotation"}
nodes = [n for n in tree.body if getattr(n, "name", None) in names]
assert len(nodes) == len(names)
scope = dict(dataclass=dataclass, List=List, Sequence=Sequence, isfinite=isfinite, MAX_EVENTS=20000)
exec(compile(ast.Module(body=nodes, type_ignores=[]), "frozen_rotation", "exec"), scope)

def skill(entry, skill_id, cast, gcd, cd, damage, **kw):
    return dict(entry_id=entry, skill_id=skill_id, name=str(skill_id), level=kw.pop("level", 1),
                cast_ms=cast, gcd_ms=gcd, cooldown_ms=cd, damage=float(damage),
                min_damage=float(kw.pop("minimum", damage // 2)), **kw)

def simulate(specs, duration, mode, aspd, limit=20000):
    return asdict(scope["simulate_rotation"](
        [scope["RotationSkill"](**s) for s in specs], duration_ms=duration,
        mode=mode, aspd_ms=aspd, max_events=limit))

rows = []
def case(name, skills, duration, mode="priority", aspd=140, limit=20000, error=False):
    row = dict(name=name, skills=skills, duration_ms=duration, mode=mode, aspd_ms=aspd, max_events=limit)
    try:
        result = simulate(skills, duration, mode, aspd, limit)
    except ValueError as e:
        assert error, (name, str(e))
        row["error"] = str(e)
    else:
        assert not error, name
        row["expected"] = result
    rows.append(row)

mix = [
    skill(1, 14, 237, 100, 700, 14000, auto_cast_target=2, motion_ms=40),
    skill(2, 19, 981, 400, 1500, 85000, auto_cast_target=3),
    skill(3, 28, 140, 200, 900, 7000),
    skill(4, 19, 555, 30, 100, 43000, level=2),
    skill(5, 20, 0, 0, 0, 31000, auto_only=True, enabled=False),
]
for mode in ("fixed", "priority", "optimal"):
    case("shared-cooldown-" + mode, mix, 4075, mode)
case("single-layer-auto", [skill(1, 14, 50, 150, 200, 103, auto_cast_target=2),
    skill(2, 19, 900, 900, 1000, 300, auto_cast_target=3, auto_only=True),
    skill(3, 28, 0, 0, 0, 900, auto_only=True)], 550)
case("same-id-auto-ignored", [skill(1, 14, 100, 50, 200, 100, auto_cast_target=2),
    skill(2, 14, 500, 0, 400, 999, auto_only=True, level=2)], 800)
case("missing-auto-target", [skill(1, 14, 50, 0, 100, 123, auto_cast_target=99)], 310)
case("finish-at-boundary", [skill(1, 14, 1000, 0, 0, 99, auto_cast_target=2),
    skill(2, 28, 9999, 999, 5000, 42, auto_only=True)], 1000)
case("finish-after-boundary", [skill(1, 14, 1001, 0, 0, 99, auto_cast_target=2),
    skill(2, 28, 0, 0, 0, 42, auto_only=True)], 1000)
case("cooldown-only", [skill(1, 14, 0, 0, 123, 100, uses_aspd=False)], 500)
case("ties-and-wait", [skill(1, 14, 0, 200, 700, 200), skill(2, 19, 200, 200, 0, 200),
    skill(3, 28, 0, 200, 800, 200)], 2300, "optimal")
case("deliberate-wait", [skill(1, 14, 0, 200, 1000, 10000), skill(2, 19, 600, 200, 0, 1000)], 3950, "optimal")
case("heuristic-long-window", [skill(1, 14, 1000, 1500, 2000, 100),skill(2, 19, 500, 1000, 5000, 600)], 21000, "optimal")
case("compensated-large-total", [skill(1, 14, 0, 1, 100, 2**53),
    skill(2, 19, 0, 1, 0, 1)], 6, "priority", aspd=0)
case("zero-interval", [skill(1, 14, 0, 0, 0, 40, uses_aspd=False)], 100, error=True)
case("event-limit", [skill(1, 14, 0, 0, 1, 40, uses_aspd=False)], 100, limit=4, error=True)
case("duplicate-card", [skill(1, 14, 1, 1, 0, 40), skill(1, 19, 1, 1, 0, 40)], 100, error=True)
case("only-auto", [skill(1, 14, 0, 0, 0, 40, auto_only=True)], 100, error=True)
case("no-active", [skill(1, 14, 0, 0, 0, 40, enabled=False)], 100, error=True)

# Reuse a fixed set of representative real builds with matching known skill
# damage. No character/equipment re-evaluation, and no random samples.
sys.path.insert(0, str(root))
import ro_core as core
delay_lua = (root / "data/skilldelaylist.lua").read_text(encoding="utf-8-sig")
cached = json.loads(cache.read_text(encoding="utf-8"))
assert cached["baseline"] == baseline
real = []
for row in cached["cases"]:
    if row["case"] not in {"case-001.json", "case-003.json", "case-004.json", "case-016.json", "case-022.json", "case-051.json"}:
        continue
    assert row["outcome"] == "calculated"
    skill_info = row["damage"]["skill"]
    timing = core.stage24_calculate_skill_timing_from_effects(
        skill_name=skill_info["name"], skill_code=skill_info["code"], skill_level=skill_info["level"],
        lua_text=delay_lua, effect_dict={(name, unit): [(v, "") for v in vs] for name, unit, vs in row["numeric_effects"]},
        total_dex=row["stats"]["stats"]["DEX"]["total"], total_int=row["stats"]["stats"]["INT"]["total"])
    assert timing["available"], row["case"]
    assert row["status"]["aspd"]["supported"], row["case"]
    t = timing["desktop_runtime"]
    aspd = (200 - max(0, min(193, int(row["status"]["aspd"]["value"])))) * 20
    specs = [skill(1, skill_info["skill_id"], int(t["cast_total_ms"]), int(t["global_post_ms"]), int(t["cooldown_ms"]),
                   row["damage"]["total_damage"], level=skill_info["level"], minimum=row["damage"]["total_damage_min"])]
    real.append(dict(case=row["case"], skills=specs, aspd_ms=aspd, duration_ms=2500, mode="priority",
                     expected=simulate(specs, 2500, "priority", aspd)))
assert len(real) == 6
payload = dict(baseline=baseline, source_sha256=hashlib.sha256(source).hexdigest(), synthetic=rows, real=real)
encoded = (json.dumps(payload, sort_keys=True, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n").encode("utf-8")
if sys.argv[4:] == ["--check"]:
    assert destination.read_bytes() == encoded, "rotation oracle differs from frozen source"
elif not sys.argv[4:]:
    destination.write_bytes(encoded)
else:
    raise ValueError("expected optional --check")
print(f"{len(rows)} synthetic, {len(real)} cached real rotation cases")
