"""Frozen selected/passive buff stage oracle. Original catalog labels are used
only for matching the exact Dot data conversion and reading Python output."""
from dataclasses import replace
from pathlib import Path
import json
import re
import sys

HERE = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core

runtime = core.build_production_core_runtime(root / "data")
converted = json.loads((HERE / "fixtures" / "migrated_catalogs" / "buff_entries.json").read_text(encoding="utf8"))
entries = runtime.data.skill_entries
assert len(converted["entries"]) == len(entries)
for row, (name, source) in zip(converted["entries"], entries.items()):
    assert row["legacy_label"] == name
    lines = source["code"] if isinstance(source["code"], list) else source["code"].splitlines()
    # Frozen 慈悲術 accepts two missing outer close-parens through its
    # regex. The value is independently verified by the original calculation.
    if row["id"] == "custom:b7feb9c47b245e509323507a1512781c":
        corrections = {"AddExtParam(0,106,10 + math.floor(temp)",
                       "AddExtParam(0,107,10 + math.floor(temp)"}
        assert corrections <= set(lines)
        lines = [line + ")" if line in corrections else line for line in lines]
    # A source-backed correction, not a modification of the frozen oracle.
    # The Python calculation below still executes its original entry. Rust
    # differential tests assert the exact six-stat delta for these two IDs.
    if row["id"] in {
        "custom:2d69467e53385de0b910cd9abfe13230",
        "custom:09b5ec0830555a2b8c6b6d561befefb8",
    }:
        lines = lines + [f"AddExtParam(1, {stat}, 10)" for stat in range(103, 109)]
    if row["id"] == "custom:fb3943eb2d0e51618c01ddbdea14afa4":
        lines = lines + ["SubSPconsumption(5)", "SubSFCTEquipPermill(300, 0)"]
    if row["id"] == "custom:6ba4053c7cbb504ba6b156ce99bae671":
        lines = lines + ["NoDispell(1)"]
    if row["buff_ids"] == [796]:
        lines = lines + ["AddExtParam(1, 49, 30)", "AddExtParam(1, 50, 30)"]
    assert row["effect_lines"] == lines, name

# Catalog-wide tests use a known synthetic weapon and fixed input levels.
# They exercise execution, not live equipment legality.
blocks = {1: 'Type = "Mweapon", Stat = {0,1,100,20,3,0,0,10,0,0,1}\n'
             'OnStartEquip = function()\nAddExtParam(1,104,20)\n'
             'EnableSkill(2,4)\nif GUSklv(2347) > 0 then\nAddExtParam(1,104,9)\nend\nend'}
data = replace(runtime.data, equipment_data=blocks,
               parsed_items={1: {"name": "buff-probe"}}, skill_buffs=None)
base = [10, 20, 30, 40, 50, 60, 7, 8, 9, 10, 11, 12]
job = 4255
get_values = {19: job, 11: 260, 12: 60,
              **{core.BASE_STAT_GIDS[n]: v for n, v in zip(core.BASE_STAT_NAMES, base)}}

# Only test-side conversion of frozen labels to typed bucket identities.
# Every numeric label must be classified; unexpected labels fail closed.
mapping = {}
def register(label, unit, metric, target="Global", direction="Neutral"):
    key = (label, unit)
    value = [metric, target, direction, "Percent" if unit == "%" else "Flat"]
    assert key not in mapping or mapping[key] == value, (key, mapping.get(key), value)
    mapping[key] = value

for param, label in data.effect_map.items():
    for unit in ("", "%"):
        register(label, unit, f"Parameter({param})")
for label, unit, metric, direction in (
    ("技能後延遲", "%", "AfterSkillDelay", "Neutral"),
    ("變動詠唱時間", "%", "VariableCast", "Neutral"),
    ("修煉ATK", "", "MasteryAtk", "Neutral"),
    ("神威ATK", "", "KamuiAtk", "Neutral"),
    ("誘導攻擊機率", "%", "GuideAttack", "Neutral"),
    ("治癒量", "%", "HealingGiven", "Neutral"),
    ("遠距離物理傷害", "%", "Damage(Ranged)", "Outgoing"),
    ("近距離物理傷害", "%", "Damage(Melee)", "Outgoing"),
    ("爆擊傷害", "%", "Damage(Critical)", "Outgoing"),
):
    register(label, unit, metric, direction=direction)
deps = runtime.core.dependencies
for kind, suffix, names in (
    ("Race", "型怪", deps.require("race_map")),
    ("Element", "對象", deps.require("element_map")),
    ("Size", "敵人", data.size_map),
    ("Class", "階級", deps.require("class_map")),
):
    for id, label in names.items():
        target = f"Selected({kind}, {id})"
        for damage, cn in (("Physical", "物理"), ("Magical", "魔法")):
            register(f"對 {label} {suffix}的{cn}傷害", "%", f"Damage({damage})", target, "Outgoing")
            if kind in ("Element", "Size", "Class"):
                register(f"受到 {label} {suffix}的{cn}傷害", "%", f"Damage({damage})", target, "Incoming")
        if kind == "Element":
            register(f"{label} 的魔法傷害", "%", "Damage(MagicAttackElement)", target, "Outgoing")
            register(f"對 {label} 攻擊抗性", "%", "ElementResistance", target, "Incoming")
        if kind == "Race":
            register(f"受到 {label} 型怪的傷害", "%", "Damage(Any)", target, "Incoming")
            for damage, cn in (("PhysicalDefense", "物理防禦"), ("MagicDefense", "魔法防禦"),
                               ("PhysicalResistance", "物理抗性"), ("MagicResistance", "魔法抗性")):
                register(f"無視 {label} 型怪的{cn}", "%", f"Ignore({damage})", target, "Outgoing")
# The original skill name table is not one-to-one globally. The observed
# buff operands determine which stable ID is intended, rather than guessing.
used_skill_ids = set(map(int, re.findall(r"(?:Add|Sub)Damage_(?:passive_)?SKID\(\s*1\s*,\s*(\d+)",
                                      "\n".join(line for row in converted["entries"] for line in row["effect_lines"])
                                      + data.skillbuff_text)))
for id in used_skill_ids:
    name = data.skill_map[id]
    for suffix, stage in (("裝備段", "SkillEquipment"), ("技能段", "SkillPassive")):
        register(f"技能【{name}】傷害({suffix})", "%", f"Damage({stage})",
                 f"Selected(Skill, {id})", "Outgoing")

def project_buckets(values):
    buckets = []
    for (label, unit), vals in values.items():
        if label.startswith(("❌ if 條件不成立 : ", "✅ if 條件成立 : ")) and unit == "":
            continue  # control-flow presentation, not a numeric effect
        if label in ("🛠️ 類型：Mweapon", "武器屬性：無屬性", "武器類型", "武器ATK", "武器MATK", "武器等級",
                     "可使用【單手劍使用熟練度】Lv.", "武器體型修正"):
            continue
        assert (label, unit) in mapping, (label, unit)
        buckets.append([mapping[label, unit], sum(v for v, _ in vals)])
    return buckets

def run(name, ids, learned, gear):
    context = core.CalculationContext(enabled_skill_levels=dict(learned))
    request = core.EquipmentEffectRequest(
        get_values=get_values, refine_inputs={4: 0} if gear else {},
        slots=[core.EquipmentSlotInput("右手(武器)", 4, "buff-probe")] if gear else [],
        enabled_skill_names=ids, ignore_slot_restrictions=True)
    phases = []
    def trace(frame, event, arg):
        if frame.f_code.co_name == "_sync_equipment_stat_context":
            if event == "return":
                phases.append([context.variables[f"total_{n}"] for n in core.BASE_STAT_NAMES])
            return trace
    prev = sys.gettrace()
    try:
        sys.settrace(trace)
        result = core.calculate_equipment_effects(request, data, context=context,
                    dependencies=core.fork_core_dependencies(runtime.core.dependencies))
    finally:
        sys.settrace(prev)
    assert len(phases) == 3, (name, phases)
    # Exact totals for every numeric parameter label in the frozen mapping;
    # also preserve all legacy keys/terms for later diagnosis, not an oracle rewrite.
    values = result.legacy_effect_dict
    parameters = []
    for param, label in data.effect_map.items():
        for unit in ("", "%"):
            terms = [v for v, _ in values.get((label, unit), ())]
            if terms:
                parameters.append([param, unit, sum(terms)])
    return {"name": name, "gear": gear, "learned": learned, "selected": [
            row["id"] for row in converted["entries"] if row["legacy_label"] in ids],
            "phases": phases, "enabled": context.enabled_skill_levels,
            "used": sorted(context.used_skill_levels), "parameters": parameters, "buckets": project_buckets(values),
            "perfect_size": bool(values.get(("武器體型修正", "%"))),
            "legacy": [[k, u, [v for v, _ in vals]] for (k, u), vals in values.items()],
            "warnings": result.warnings}

cases = []
for row in converted["entries"]:
    refs = sorted({int(n) for n in re.findall(r"GetSkillLevel\(\s*(\d+)\s*\)", "\n".join(row["effect_lines"]))})
    cases.append(run(row["id"], [row["legacy_label"]], [[n, 5] for n in refs], True))
for skill, body in re.findall(r"\[(\d+)\]\s*=\s*\{(.*?)\}", data.skillbuff_text, re.S):
    refs = sorted({int(skill)} | {int(n) for n in re.findall(r"GSklv\(\s*(\d+)\s*\)", body)})
    for level in (1, 5, 10):
        cases.append(run(f"passive:{skill}:{level}", [], [[n, level] for n in refs], True))
# A selected skill changes the equipment pass, another skill is deferred,
# and the following empty build must shed the prior equipment grant and state.
deferred = next(row["legacy_label"] for row in converted["entries"]
                if any("total_AGI" in l for l in row["effect_lines"]))
cases.append(run("ordered-multiple", [deferred, "波利蛋糕"], [[2347, 5]], True))
cases.append(run("unequipped", [], [], False))
out = HERE / "target" / "reference" / "buffs.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps({"blocks": blocks, "base": base, "job": job, "get": get_values,
                           "cases": cases}, ensure_ascii=False), encoding="utf8")
print(f"Buff reference: {len(cases)} cases")
