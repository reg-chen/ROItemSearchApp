"""Export all referenced combo rules and original slot ordering for Rust CI."""
import json
import sys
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
