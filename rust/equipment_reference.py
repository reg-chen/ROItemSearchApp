"""Export all referenced combo rules and original slot ordering for Rust CI."""
import json
import sys
from math import isclose
from pathlib import Path

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core

runtime = core.build_production_core_runtime(root / "data")
blocks = runtime.data.equipment_data
links = {}
required = {}
for item, block in blocks.items():
    if not block:
        continue
    ids = core.extract_combi_ids(block)
    if ids:
        links[item] = ids
        for combo in ids:
            if blocks.get(combo):
                required[combo] = sorted(core.extract_combo_items(blocks[combo]))


def expected(slots):
    owners = {}
    for slot, items in sorted(slots, key=lambda pair: (pair[0] != 4, pair[0])):
        for item in items:
            owners.setdefault(item, slot)
    active = {}
    for item in sorted(owners, key=lambda key: (owners[key] != 4, key)):
        for combo in links.get(item, []):
            if combo in required and all(member in owners for member in required[combo]):
                active.setdefault(combo, (combo, item, owners[item]))
    return list(active.values())


cases = []
seen = set()
for source, combos in links.items():
    for combo in combos:
        if combo not in required or combo in seen:
            continue
        seen.add(combo)
        items = [source] + [item for item in required[combo] if item != source]
        slots = [(10, [source]), (4, items[1:])] if len(items) > 1 else [(4, items)]
        cases.append((slots, expected(slots)))
        partial = [(10, items[:-1])] if len(items) > 1 else []
        cases.append((partial, expected(partial)))

out = Path(__file__).resolve().parent / "target" / "reference" / "equipment.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps({
    "blocks": {key: block for key, block in blocks.items() if block and
               ("Combiitem" in block or key in required)},
    "links": links, "required": required, "cases": cases,
}), encoding="utf-8")


# Compare raw TWRO block extraction and override precedence independently of
# derived attack-trigger entries created by the production runtime.
raw_blocks = {}
for name in ("EquipmentProperties.lua", "USER_EquipmentProperties.lua"):
    source = (root / "data" / name).read_text(encoding="utf-8-sig")
    raw_blocks.update(core.parse_equipment_blocks(source, verbose=False))
(out.parent / "equipment_blocks.json").write_text(
    json.dumps(raw_blocks, ensure_ascii=False), encoding="utf-8"
)

# Independent legacy-output checks for high-risk semantic distinctions.
# These labels are test/oracle data only, never Rust calculation keys.
effect_cases = json.loads(
    (Path(__file__).resolve().parent / "fixtures" / "effects.json").read_text(encoding="utf-8")
)
for case in effect_cases:
    actual = core.parse_lua_effects_with_variables(
        case["call"], {}, {}, 0,
        runtime.data.unit_map, runtime.data.size_map, runtime.data.effect_map,
        context=core.CalculationContext(),
        dependencies=core.fork_core_dependencies(runtime.core.dependencies),
    )
    if actual != case["legacy"]:
        raise ValueError(f"Semantic oracle mismatch: {case['call']} {actual!r} != {case['legacy']!r}")
print(f"Verified {len(effect_cases)} semantic reference cases against frozen Python")

# Numerical oracle: same ordered ATK effects, fresh context per program.
evaluation_cases = json.loads(
    (Path(__file__).resolve().parent / "fixtures" / "evaluation.json").read_text(encoding="utf-8")
)
for case in evaluation_cases:
    context = core.CalculationContext(
        slot_grades={3: 2},
        weapon_level_map={4: 5},
        armor_level_map={4: 2},
        weapon_type_map={4: 3},
        slot_item_id_map={4: 9999999999},
        enabled_skill_levels={5227: 2},
        pure_jobs=[0, 4307],
        variables={"total_DEX": 120, "premium_pc_cafe": 2},
    )
    actual = core.parse_lua_effects_with_variables(
        case["script"], {3: 7, 4: 12}, {35: 80}, {3: 1, 4: 4},
        runtime.data.unit_map, runtime.data.size_map, runtime.data.effect_map,
        current_location_slot=4, context=context,
        dependencies=core.fork_core_dependencies(runtime.core.dependencies),
    )
    values = [line for line in actual if line.startswith("ATK +")]
    expected_values = [f"ATK +{value}" for value in case["expected"]]
    diagnostics = sum("無法解析" in line or "無法計算" in line for line in actual)
    if values != expected_values or diagnostics != case["diagnostics"]:
        raise ValueError(f"Evaluation oracle mismatch: {case['name']} {actual!r}")
print(f"Verified {len(evaluation_cases)} evaluation reference cases against frozen Python")

# Compare the actual numeric inputs consumed by the frozen formulas, not the
# rounded build_effect_totals display. Labels exist only in this oracle.
aggregation_cases = json.loads(
    (Path(__file__).resolve().parent / "fixtures" / "aggregation.json").read_text(encoding="utf-8")
)
bucket_count = 0
for case in aggregation_cases:
    context = core.CalculationContext()
    effect_dict = {}
    for index, script in enumerate(case["scripts"]):
        lines = core.parse_lua_effects_with_variables(
            script, {}, {}, 0,
            runtime.data.unit_map, runtime.data.size_map, runtime.data.effect_map,
            hide_unrecognized=False, context=context,
            dependencies=core.fork_core_dependencies(runtime.core.dependencies),
        )
        core.add_effect_lines(effect_dict, lines, str(index))
    expected_keys = set()
    for bucket in case["totals"]:
        key = (bucket["legacy_key"], bucket["legacy_unit"])
        expected_keys.add(key)
        actual = [value for value, _source in effect_dict[key]]
        if actual != bucket["terms"]:
            raise ValueError(f"Aggregation oracle {case['name']}: {key!r} {actual!r} != {bucket['terms']!r}")
        combined = None
        for value in actual:
            combined = core._combine_effect_value(*key, combined, value)
        # Cooldown alone has an intentional conversion at the source boundary.
        if bucket["metric"] != "SkillCooldown":
            expected = bucket["numerator"] / bucket["divisor"]
            if key[1] == "秒":
                expected /= 1000
            if not isclose(combined, expected, rel_tol=1e-12, abs_tol=1e-12):
                raise ValueError(f"Aggregation total {case['name']}: {key!r} {combined!r} != {expected!r}")
        bucket_count += 1
    for skill, level in case["grants"].items():
        name = runtime.core.dependencies.require("skill_map")[int(skill)]
        key = (f"可使用【{name}】Lv.", "")
        expected_keys.add(key)
        actual = max(value for value, _source in effect_dict[key])
        if actual != level:
            raise ValueError(f"Grant oracle {case['name']}: {skill} {actual} != {level}")
    if set(effect_dict) != expected_keys:
        raise ValueError(f"Aggregation keys {case['name']}: {set(effect_dict) ^ expected_keys}")
print(f"Verified {len(aggregation_cases)} aggregation reference cases, {bucket_count} numeric buckets")

# Independent call into the frozen full timing entry point, not a duplicate
# formula. Skill labels are synthetic test-only identities.
fixed_cast_cases = json.loads(
    (Path(__file__).resolve().parent / "fixtures" / "fixed_cast.json").read_text(encoding="utf-8")
)
for case in fixed_cast_cases:
    effect_dict = {}
    for term in case["terms"]:
        label = "固定詠唱時間" if term["skill"] is None else f"技能【fixture-{term['skill']}】固定詠唱時間"
        unit, value = ("秒", term["signed"] / 1000) if term["unit"] == "Milliseconds" else ("%", term["signed"] / 10)
        effect_dict.setdefault((label, unit), []).append((value, "fixture"))
    lua = "[SKID.FIXTURE] = { SkillCastFixedDelay = {" + str(case["base_ms"]) + "} }"
    actual = core.stage24_calculate_skill_timing_from_effects(
        skill_name=f"fixture-{case['skill']}", skill_level=1, skill_code="FIXTURE",
        lua_text=lua, effect_dict=effect_dict, total_dex=0, total_int=0,
    )
    if not actual["available"]:
        raise ValueError(f"Fixed-cast oracle unavailable: {case['name']}: {actual!r}")
    for name, value in (
        ("flat_delta_ms", actual["modifiers"]["equip_fixed_ms"]),
        ("percent_delta", actual["modifiers"]["equip_fixed_percent"]),
        ("final_ms", actual["selected"]["fixed_ms"]),
    ):
        if not isclose(value, case[name], rel_tol=1e-12, abs_tol=1e-9):
            raise ValueError(f"Fixed-cast oracle {case['name']} {name}: {value!r} != {case[name]!r}")
print(f"Verified {len(fixed_cast_cases)} fixed-cast timing reference cases")

# Variable cast has two independent multipliers. Compare the same typed
# synthetic terms against the frozen formula entry point, including its
# skill-specific flat adjustment (not generated by current equipment Lua).
variable_cast_cases = json.loads(
    (Path(__file__).resolve().parent / "fixtures" / "variable_cast.json").read_text(encoding="utf-8")
)
for case in variable_cast_cases:
    effect_dict = {}
    for term in case["terms"]:
        label = "變動詠唱時間" if term["skill"] is None else f"技能【fixture-{term['skill']}】變動詠唱時間"
        unit, value = ("秒", term["signed"] / 1000) if term["unit"] == "Milliseconds" else ("%", term["signed"])
        effect_dict.setdefault((label, unit), []).append((value, "fixture"))
    lua = "[SKID.FIXTURE] = { SkillCastStatDelay = {" + str(case["base_ms"]) + "} }"
    actual = core.stage24_calculate_skill_timing_from_effects(
        skill_name=f"fixture-{case['skill']}", skill_level=1, skill_code="FIXTURE",
        lua_text=lua, effect_dict=effect_dict, total_dex=case["total_dex"],
        total_int=case["total_int"],
    )
    if not actual["available"]:
        raise ValueError(f"Variable-cast oracle unavailable: {case['name']}: {actual!r}")
    for name, value in (
        ("base_stat", actual["modifiers"]["base_stat"]),
        ("stat_reduction_percent_rounded", actual["modifiers"]["stat_cast_reduction_percent"]),
        ("equipment_percent_delta", actual["modifiers"]["equip_variable_percent"]),
        ("skill_flat_delta_ms", actual["modifiers"]["selected_variable_cast_ms"]),
        ("final_ms", actual["selected"]["variable_ms"]),
    ):
        if not isclose(value, case[name], rel_tol=1e-12, abs_tol=1e-9):
            raise ValueError(f"Variable-cast oracle {case['name']} {name}: {value!r} != {case[name]!r}")
print(f"Verified {len(variable_cast_cases)} variable-cast timing reference cases")
