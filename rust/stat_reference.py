"""Project frozen Python stat calculations to ID-ordered reference inputs.

Synthetic cases exercise stage boundaries, not game equipment legality. Real
builds are only projected after the original CharacterBuild has calculated
them; this does not test Rust legacy import or full buff/equipment execution.
"""
from collections import defaultdict
from dataclasses import replace
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
OUT = HERE / "target" / "reference"
root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core
from real_build_reference import PARTS

runtime = core.build_production_core_runtime(root / "data")
stats = core.BASE_STAT_NAMES

def vector(values):
    return [values[name] for name in stats]

def breakdown(values):
    return {key: vector({name: row[key] for name, row in values.items()})
            for key in ("base", "job", "equip", "base_equip", "job_equip", "total", "focus")}


jobs = [{"id": int(job_id), "bonus": row["TJobMaxPoint"], "pure_jobs": row["GetPureJob"]}
        for job_id, row in sorted(runtime.data.job_dict.items())]
assert jobs == json.loads((HERE / "data" / "json" / "jobs.json").read_text(encoding="utf-8"))
raw = {int(key): value for key, value in json.loads(
    (OUT / "equipment_blocks.json").read_text(encoding="utf-8")).items()}
# Bypass legacy name ambiguity using one-to-one synthetic lookup names.
data = replace(runtime.data, equipment_data=raw,
               item_name_index={str(item): [item] for item in raw})
static = {}
metadata = {}
for item in raw:
    req = core.EquipmentEffectRequest(slots=[
        core.EquipmentSlotInput("頭上", 10, str(item))])
    values = core.precompute_base_equipment_stats(req, data)
    static[item] = vector(values.base_equipment_stats)
    context = core.CalculationContext()
    core._prepare_equipment_context(req, data, context)
    metadata[item] = [getattr(context, mapping).get(10, 0) for mapping in (
        "weapon_level_map", "armor_level_map", "weapon_type_map",
        "weapon_atk_map", "weapon_matk_map")]

# Independent complete Python equipment-stage evaluation (including repeated
# attachments and one active combo). IDs and names are synthetic, only for
# verifying precedence and source multiplicity, not a random legal loadout.
blocks = {
    1: 'Type = "armor", Stat = {0,3,0,0,7,5,0,0,0,0,1,2,3,4,5,6,7}\n'
       'Combiitem = {4}\nOnStartEquip = function()\n'
       'AddExtParam(1, 103, total_STR)\nAddExtParam(1, 104, skill_focus_AGI)\nend',
    2: 'Type = "armor", Stat = {0,0,0,0,2,0,0,0,0,0,1,0,0,0,0,0,0}\n'
       'OnStartEquip = function()\nAddExtParam(1, 107, skill_focus_DEX)\nend',
    3: 'Type = "armor", Stat = {0,-2,0,0,0,0,0}\nOnStartEquip = function()\n'
       'AddExtParam(1, 103, 4)\nAddExtParam(1, 234, 2)\nend',
    4: 'Item = {1, 2}\nOnStartEquip = function()\nAddExtParam(1, 103, 9)\nend',
}
synthetic_data = replace(runtime.data, equipment_data=blocks,
                         parsed_items={item: {"name": f"stat-fixture-{item}"} for item in (1, 2, 3)},
                         skill_entries={}, skill_buffs=None, skillbuff_text="")
base = [10,20,30,40,50,60,70,80,90,100,110,120]
stages = []
for job_id in (0, 4255):
    for include in (False, True):
        context = core.CalculationContext()
        context.include_job_bonus = include
        request = core.EquipmentEffectRequest(
            get_values={19: job_id, **{core.BASE_STAT_GIDS[name]: value for name, value in zip(stats, base)}},
            slots=[core.EquipmentSlotInput("頭上", 10, "stat-fixture-1", cards=["stat-fixture-3", "stat-fixture-3", "stat-fixture-3"]),
                   core.EquipmentSlotInput("鎧甲", 2, "stat-fixture-2")],
            ignore_slot_restrictions=True)
        deps = core.fork_core_dependencies(runtime.core.dependencies)
        initial = core.precompute_base_equipment_stats(request, synthetic_data, context=context, dependencies=deps)
        result = core.calculate_equipment_effects(request, synthetic_data, context=context, dependencies=deps)
        final = core.calculate_stat_breakdown(
            base_values=initial.base_stats, job_bonus=initial.job_stats,
            effect_dict=result.legacy_effect_dict, base_equipment_stats=initial.base_equipment_stats,
            integer_effects=True)
        stages.append({"job_id": job_id, "include": include, "expected": breakdown(final)})

real = []
name_index = defaultdict(list)
for item, row in runtime.data.parsed_items.items():
    name_index[row["name"]].append(item)
for case in json.loads((OUT / "real-builds.json").read_text(encoding="utf-8"))["cases"]:
    if case["outcome"] == "slot_rejected":
        continue
    summary = case["stats"]["stats"]
    effects = {(name, unit): values for name, unit, values in case["numeric_effects"]}
    entries = [effects.get((name, ""), []) for name in stats]
    # Convert numeric/string legacy values exactly as the frozen stat helper
    # does. The Rust comparison receives numeric operands, no display keys.
    normalized = []
    for values in entries:
        group = []
        for value in values:
            if isinstance(value, bool):
                value = int(value)
            if not isinstance(value, (int, float)):
                try:
                    value = float(str(value).strip())
                except (TypeError, ValueError):
                    continue
                if value.is_integer():
                    value = int(value)
            # All reviewed stat opcodes are integral or exact tenths.
            if isinstance(value, float):
                assert value * 10 == round(value * 10), (case["case"], value)
                group.append([round(value * 10), True])
            else:
                group.append([value, False])
        normalized.append(group)
    expected = core.calculate_stat_breakdown(
        base_values={name: row["base"] for name, row in summary.items()},
        job_bonus={name: row["job"] for name, row in summary.items()},
        base_equipment_stats={name: row["base_equip"] for name, row in summary.items()},
        effect_dict=effects, integer_effects=True)
    for name, row in summary.items():
        assert all(expected[name][key] == value for key, value in row.items()), (case["case"], name)
    # Primary items in this real corpus all resolve uniquely. Fail on any
    # ambiguity instead of taking the first ID or conflating names.
    build = json.loads((HERE / "fixtures" / "real_builds" / case["case"]).read_text(encoding="utf-8"))
    main_gear = []
    for part, slot in PARTS.items():
        name = str(build.get(part + "_equip", "")).strip()
        if not name:
            continue
        ids = name_index[name]
        assert len(ids) == 1 and ids[0] in raw, (case["case"], slot, ids)
        main_gear.append([slot, ids[0]])
    real.append({"case": case["case"], "job_id": int(case["stats"]["JOB"]),
                 "main_gear": main_gear,
                 "entries": normalized, "expected": breakdown(expected)})

(OUT / "stats.json").write_text(json.dumps({
    "jobs": jobs, "static": static, "metadata": metadata, "blocks": blocks, "base": base,
    "stages": stages, "real": real,
}, separators=(",", ":")), encoding="utf-8")
print(f"Stat oracle: {len(jobs)} jobs, {len(static)} raw blocks, {len(stages)} synthetic equipment stages, {len(real)} real aggregate projections")
