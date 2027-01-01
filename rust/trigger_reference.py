"""Frozen trigger oracle. Dot JSON is checked against the original Lua
catalogs; original predicates and evaluator produce expected traces.
Synthetic placements isolate rule gating, not game equipment legality."""
import json
import re
import sys
from pathlib import Path
from dataclasses import replace

HERE = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core
from skill_buffs import _meets_rule, _array
from evaluation_reference import instrument, Trace

runtime = core.build_production_core_runtime(root / "data")
data = runtime.data
legacy_skills = data.skill_buffs
skill_rows = json.loads((HERE / "fixtures/migrated_catalogs/skill_triggers.json").read_text(encoding="utf8"))
attack_rows = json.loads((HERE / "fixtures/migrated_catalogs/attack_triggers.json").read_text(encoding="utf8"))
buffs = json.loads((HERE / "fixtures/migrated_catalogs/buff_entries.json").read_text(encoding="utf8"))
buff_ids = {e["legacy_label"]: e["id"] for e in buffs["entries"]}
raw_attacks = core.read_attack_triggers((root / "data/USER_AttackTriggers.lua").read_text(encoding="utf-8-sig"))
assert len(skill_rows["rules"]) == len(legacy_skills.rules) == 83
assert len(attack_rows["items"]) == len(raw_attacks) == 304
code_ids, _, _ = core.stage19_load_skill_csv_maps(root/"data")
def official_ids(codes):
    return [code_ids["BA_FROSTJOKE" if c=="BA_FROSTJOKER" else c] for c in codes]
for binding in skill_rows["bindings"]:
    assert binding["buff_entry_id"] == buff_ids[binding["legacy_label"]]
    assert binding["skill_ids"] == official_ids(binding["source_skill_codes"])
for row in skill_rows["rules"]:
    assert row["skill_ids"] == official_ids(row["source_skill_codes"])
trace = Trace()
parser = instrument(core, trace)

def run_script(block, gear, slot=None, grade=0):
    refines = {g["slot"]: g["refine"] for g in gear}
    grades = {g["slot"]: g["grade"] for g in gear}
    context = core.CalculationContext(slot_grades=grades)
    trace.reset(0)
    lines = parser(block, refines, {}, grade, data.unit_map, data.size_map, data.effect_map,
                   hide_unrecognized=False, current_location_slot=slot, context=context,
                   dependencies=core.fork_core_dependencies(runtime.core.dependencies))
    return {"steps": trace.export(), "lines": lines}

def piece(slot, item, refine=20, grade=4, cards=None, enchants=None):
    return dict(slot=slot, item=item, refine=refine, grade=grade,
                cards=cards or [], enchants=enchants or [])

def owners(gear):
    out = {}
    for g in sorted(gear, key=lambda g: (g["slot"] != 4, g["slot"])):
        for item in [g["item"], *g["cards"], *g["enchants"]]:
            if item is not None:
                out.setdefault(item, (g["refine"],g["grade"]))
    return out

def skill_case(row, raw, variant):
    # Select the same existing buff or dynamic skill as frozen SkillBuffCatalog.
    code = _array(raw["Skills"])[0]
    name = legacy_skills.names[code][0]
    selected = [buff_ids[name]] if name in buff_ids else []
    dynamic = [] if selected else [row["skill_ids"][0]]
    item = raw["Item"]
    required = list(_array(raw.get("Requires")))
    partners = list(_array(raw.get("Partners")))
    if not partners and "Sum" in raw:
        partners = required[:]
    partner = partners[:1]
    # Retain the right-hand slot for the desired weapon class.
    weapon_type = next(iter(_array(raw.get("WeaponTypes"))), 1)
    learned = {p[1]: p[2] for p in _array(raw.get("Learned"))}
    job = next(j for j, family in legacy_skills.jobs.items()
               if ("Jobs" not in raw or not family.isdisjoint(raw["Jobs"].values()))
               and ("PureJob" not in raw or raw["PureJob"] in family))
    all_items = list(dict.fromkeys([item, *required, *partner]))
    gear = [piece(4, 9999999991)] + [piece(200+i, id) for i,id in enumerate(all_items)]
    if variant == "missing_item":
        gear = [g for g in gear if g["item"] != item]
    elif variant == "missing_required":
        absent = next(i for i in required if i != item)
        gear = [g for g in gear if g["item"] != absent]
    elif variant == "missing_partner":
        absent = partner[0]
        gear = [g for g in gear if g["item"] != absent]
    elif variant == "refine":
        next(g for g in gear if g["item"]==item)["refine"] = raw["Refine"]-1
    elif variant == "grade":
        next(g for g in gear if g["item"]==item)["grade"] = raw["Grade"]-1
    elif variant == "sum":
        for g in gear:
            if g["item"] in [item,*partner]:
                g["refine"] = 0
    elif variant == "learned":
        learned = {}
    elif variant == "job":
        job = next(j for j, family in legacy_skills.jobs.items()
                   if ("Jobs" in raw and family.isdisjoint(raw["Jobs"].values()))
                   or ("PureJob" in raw and raw["PureJob"] not in family))
    elif variant == "weapon":
        weapon_type = next(v for v in range(24) if v not in raw["WeaponTypes"].values())
    equipped = owners(gear)
    active = []
    available = False
    for spec, rule in zip(skill_rows["rules"],legacy_skills.rules):
        if rule["Item"] not in equipped:
            continue
        other = _meets_rule(rule,equipped,learned,legacy_skills.jobs[job],weapon_type)
        if other is None:
            continue
        if not any(name in legacy_skills.names[c] for c in _array(rule["Skills"])):
            continue
        available = True
        refine = equipped[rule["Item"]][0]
        block = "\n".join(_array(rule["Effects"])).format(refine=refine,weapon=other,above6=max(0,refine-6))
        active.append({"rule":spec["rule_code"],"item":rule["Item"],"refine":refine,
                       "partner_refine":other, "seconds":rule["Seconds"],
                       "trace":run_script(block,gear) if variant=="positive" else None})
    return {"name":row["rule_code"]+":"+variant,"gear":gear,"job":job,
            "weapon_type":weapon_type,"learned":learned,"selected":selected,
            "dynamic":dynamic,"available":available,"active":active,"execute":variant=="positive"}

skill_cases = []
for row, raw in zip(skill_rows["rules"], legacy_skills.rules):
    assert row["item_id"] == raw["Item"]
    assert row["source_skill_codes"] == list(_array(raw["Skills"]))
    assert row["effect_lines"] == list(_array(raw["Effects"]))
    checks = {"minimum_grade":"Grade","minimum_refine":"Refine",
              "minimum_combined_refine":"Sum","pure_job_id":"PureJob","seconds":"Seconds",
              "chance_pct":"Chance"}
    for field, key in checks.items():
        assert row.get(field) == raw.get(key), (row["rule_code"],field)
    for field,key in [("partner_item_ids","Partners"),("required_item_ids","Requires"),("job_ids","Jobs"),("weapon_type_ids","WeaponTypes")]:
        assert row.get(field,[]) == list(_array(raw.get(key))), (row["rule_code"],field)
    assert row.get("learned_skill_requirements",[]) == [[p[1],p[2]] for p in _array(raw.get("Learned"))]
    variants = ["positive","missing_item"]
    if raw.get("Grade",0): variants.append("grade")
    if raw.get("Refine",0): variants.append("refine")
    if raw.get("Sum",0): variants.append("sum")
    if any(i != raw["Item"] for i in _array(raw.get("Requires"))): variants.append("missing_required")
    if _array(raw.get("Partners")): variants.append("missing_partner")
    if "Jobs" in raw or "PureJob" in raw: variants.append("job")
    if "WeaponTypes" in raw: variants.append("weapon")
    if "Learned" in raw: variants.append("learned")
    for variant in variants:
        case = skill_case(row,raw,variant)
        if variant=="positive":
            assert any(a["rule"]==row["rule_code"] for a in case["active"]), case["name"]
        skill_cases.append(case)

attack_cases = []
for item_row in attack_rows["items"]:
    item = item_row["item_id"]
    old = raw_attacks[item]
    assert len(old) == len(item_row["rules"])
    for i,(spec,(desc,block)) in enumerate(zip(item_row["rules"],old)):
        assert spec["description"]==desc and "\n".join(spec["effect_lines"])==block
        groups=raw_attacks.requirements.get((item,i))
        if groups is None:
            assert not core.described_trigger_groups(desc), (item,i)
            assert not spec["requires_any_of"]
        else:
            assert spec["requires_any_of"]==[list(g) for g in groups]
        for refine in (0,20):
            owner = piece(10,item if item_row["kind"]=="equipment" else 9999999992,refine,4,
                          [item] if item_row["kind"]=="card" else [],
                          [item] if item_row["kind"]=="enchant" else [])
            gear=[owner]
            have = {int(n) for n in re.findall(r"GetRefineLevel\(\s*(\d+)\s*\)",block)}
            for slot in sorted(have-{10}):
                gear.append(piece(slot,9999999000+slot,refine,4))
            if groups:
                for j,partner in enumerate(groups[0]):
                    if partner not in owners(gear):
                        gear.append(piece(200+j,partner,refine,4))
            sock={"equipment":"equipment","card":{"card":0},"enchant":{"enchant":0}}[item_row["kind"]]
            attack_cases.append({"name":spec["rule_code"]+f":{refine}","gear":gear,
               "selection":{"slot":10,"socket":sock,"rule":spec["rule_code"]},
               "trace":run_script(block,gear,10,4),"requires":spec["requires_any_of"]})

# Full stage-order regression: note-only slots interleaved with gear, one
# learned-skill gate vs the same temporary equipment grant, actual attack
# and skill rules, and a set reading the formal note state.
blocks = {
    5739: 'Type = "special", Combiitem = {9999999901}\nOnStartEquip = function()\nAddExtParam(1,104,4)\nend',
    510192: 'Type = "Mweapon", Stat = {0,1,0,0,0,0,0,0,0,0,1}\nOnStartEquip = function()\n'
            'AddExtParam(1,103,GetSkillLevel(28))\nAddExtParam(1,104,GetSkillLevel(6515))\nend',
    400980: 'Type = "special"\nOnStartEquip = function()\nEnableSkill(6515,5)\nend',
    9999999901: 'Item = {5739,510192}\nOnStartEquip = function()\nAddExtParam(1,104,GetSkillLevel(28))\nend',
}
synthetic = replace(data,equipment_data=blocks,
                    parsed_items={id:{"name":f"probe-{id}"} for id in (5739,510192,400980)})
attack_id="custom:c47c9228f296583294e6eecf930350bd"
attack_item=next(e for e in attack_rows["items"] if e["item_id"]==5739)
attack_index=next(i for i,r in enumerate(attack_item["rules"]) if r["rule_code"]==attack_id)
desc,block=raw_attacks[5739][attack_index]
ordered = [10,102,4,11,100]
gear = [piece(11,400980,12,4),piece(4,510192,12,4),piece(10,5739,12,4)]
stage_cases=[]
for trained in (False,True):
    note = ("EnableSkill(6515,5)\n" if trained else "") + "if get(11) < 1 then\nEnableSkill(267,10)\nend\nAddExtParam(1,103,2)"
    notes = [
        {"slot":10,"refine":12,"grade":4,"script":"AddExtParam(1,104,9)\nEnableSkill(28,4)"},
        {"slot":102,"refine":0,"grade":0,"script":note},
        {"slot":100,"refine":0,"grade":0,"script":"AddExtParam(1,107,GetSkillLevel(28))"},
    ]
    byslot={g["slot"]:g for g in gear}
    bynote={n["slot"]:n for n in notes}
    slots=[]
    refines={}
    for slot in ordered:
        g=byslot.get(slot)
        n=bynote.get(slot)
        refines[slot]=g["refine"] if g else n["refine"]
        slots.append(core.EquipmentSlotInput("技能" if slot==102 else f"probe-slot-{slot}",slot,
                    f"probe-{g['item']}" if g else "",grade=g["grade"] if g else n["grade"],
                    note=n["script"] if n else ""))
    core.apply_attack_trigger_selection(slots,{("probe-slot-10",0,"probe-5739",desc,()):block})
    assert slots[0].attack_triggers
    get_values={19:4260,11:260,12:60,**{v:100 for v in core.BASE_STAT_GIDS.values()}}
    request=core.EquipmentEffectRequest(get_values=get_values,refine_inputs=refines,slots=slots,
                enabled_skill_names=["深淵殺手"],ignore_slot_restrictions=True)
    context=core.CalculationContext(enabled_skill_levels={5318:5})
    phases=[]
    def capture(frame,event,arg):
        if frame.f_code.co_name=="_sync_equipment_stat_context":
            if event=="return":
                phases.append([context.variables[f"total_{n}"] for n in core.BASE_STAT_NAMES])
            return capture
    prev=sys.gettrace()
    try:
        sys.settrace(capture)
        effect=core.calculate_equipment_effects(request,synthetic,context=context,
                     dependencies=core.fork_core_dependencies(runtime.core.dependencies))
    finally:
        sys.settrace(prev)
    assert not effect.warnings, effect.warnings
    assert len(phases)==3
    labels=[("Parameter",id,data.effect_map[id],"") for id in (103,104,107,242,243,49)]
    labels += [("Skill",id,f"技能【{data.skill_map[id]}】傷害(裝備段)","%") for id in (6515,6522,5321)]
    terms=[]
    for kind,id,label,unit in labels:
        terms.append([kind,id,[x for x,_ in effect.legacy_effect_dict.get((label,unit),[])]])
    stage_cases.append({"name":f"learned-note:{trained}","gear":gear,"order":ordered,"notes":notes,
                "attack":{"slot":10,"socket":"equipment","rule":attack_id},
                "selected":[buff_ids["深淵殺手"]],"phases":phases,"terms":terms,
                "enabled":context.enabled_skill_levels,"used":sorted(context.used_skill_levels),
                "active":trained,"blocks":blocks})

# The frozen runtime registers attack-only card/enchant entries missing from
# the regular equipment Lua only if the ID exists in iteminfo.
raw_blocks = {}
for filename in ("EquipmentProperties.lua","USER_EquipmentProperties.lua"):
    raw_blocks.update(core.parse_equipment_blocks((root/"data"/filename).read_text(encoding="utf-8-sig"),verbose=False))
attachment_ids = [e["item_id"] for e in attack_rows["items"] if e["kind"] in ("card","enchant")]
registered = sorted(i for i in attachment_ids if i not in raw_blocks and i in data.parsed_items)
assert len(registered)==25 and all(i in data.equipment_data for i in registered)
initial_ids = [i for i in attachment_ids if i in raw_blocks]
out=HERE/"target/reference/triggers.json"
out.parent.mkdir(parents=True,exist_ok=True)
out.write_text(json.dumps({"skill_cases":skill_cases,"attack_cases":attack_cases,"stage_cases":stage_cases,"registered":registered,"initial_ids":initial_ids},ensure_ascii=False),encoding="utf8")
print(f"Trigger reference: {len(skill_cases)} skill gate cases, {len(attack_cases)} attack executions")
