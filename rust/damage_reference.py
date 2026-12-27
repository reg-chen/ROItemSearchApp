"""Observe frozen Stage17 damage steps, not a duplicate damage calculator.

The formula output is an input to this stage; formula compilation/selection
and complete legacy import require their own independent parity checks.
"""
from contextlib import contextmanager
import inspect
import json
from pathlib import Path
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
OUT = HERE / "target" / "reference"
SPECIAL = ("wanzih", "poison_weak", "magic_poison", "attribute_seal", "sneak_attack",
           "dark_crow", "rush_attack", "spore_attack", "oleum_attack", "lex_aeterna")
STAGES = dict(zip(
    ("MATK%", "種族%", "體型%", "致命塗毒%", "屬性敵人%", "階級%", "特定魔物增傷%",
     "ATK%", "屬性耐受性%", "屬性魔法%", "SMATK", "技能倍率%", "屬性倍率%",
     "MRES減傷%", "MDEF減傷%", "MDEF減算", "技能增傷%(裝備段)", "技能增傷%(技能段)",
     "特殊魔法增傷", "紋章", "天怒", "前ATK", "神威ATK", "PATK", "砲彈ATK",
     "武器修煉ATK", "加油", "奇蹟/憎惡", "命中增傷%", "爆擊傷害%", "近/遠傷%",
     "RES減傷%", "DEF減傷%", "DEF減算", "靈氣劍", "後計算遠傷%", "C.RATE", "特殊物理增傷"),
    ("matk_percent", "race", "size", "edp", "target_element", "class", "specific_monster",
     "atk_percent", "element_tolerance", "magic_element", "smatk", "skill_multiplier",
     "element_multiplier", "mres", "mdef", "mdef_flat", "skill_equipment", "skill_passive",
     "magic_special", "attribute_seal", "lex_aeterna", "front_atk", "kamui_atk", "patk",
     "cannonball", "mastery_atk", "tk_power", "sg_hate", "hit_damage", "critical_damage",
     "near_far", "res", "def", "def_flat", "aura_blade", "delayed_ranged",
     "critical_rate", "physical_special")))
OPS = {1: "add_percent", 0: "percent", "raw": "raw", "+": "add", None: "subtract"}


def lane(before, bonus, raw, after):
    return dict(before=before, bonus=bonus, unrounded=raw, after=after)


def observe_lane(loc, result):
    before, bonus, mode = loc["current"], loc["bonus"], loc["mode"]
    if mode is None:
        raw = before - bonus
    elif mode == "+":
        raw = before + bonus
    else:
        raw = before * (bonus if mode == "raw" else loc["multiplier"]) + 1e-9
    return lane(before, bonus, raw, result)


def terms(core, loc):
    keys = {}
    def add(label, kind, selector=None, index=None, unit="%"):
        keys[(label, unit)] = (kind, selector, index)
    for label, kind in (
        ("物理命中傷害", "hit"), ("爆擊傷害", "critical"), ("弓攻擊力", "bow"),
        ("近距離物理傷害", "melee"), ("遠距離物理傷害", "ranged"),
        ("特定魔物物理增傷", "specific_monster_physical"), ("特定魔物魔法增傷", "specific_monster_magical")):
        add(label, kind)
    add("修煉ATK", "mastery_atk", unit="")
    add("神威ATK", "kamui_atk", unit="")
    for kind, prefix in (("physical", "物理"), ("magical", "魔法")):
        for i, name in enumerate(core.STAGE17_SIZE_NAMES):
            add(f"對 {name} 敵人的{prefix}傷害", kind, "size", i)
        for i, name in enumerate(core.STAGE17_ELEMENT_NAMES):
            add(f"對 {name} 對象的{prefix}傷害", kind, "element", i)
            if kind == "magical":
                add(f"{name} 的魔法傷害", "magic_attack_element", "element", i)
        for i, name in core.STAGE17_RACE_DAMAGE_NAMES.items():
            add(f"對 {name} 型怪的{prefix}傷害", kind, "race", i)
        for i, name in enumerate(core.STAGE17_CLASS_DAMAGE_NAMES):
            add(f"對 {name} 階級的{prefix}傷害", kind, "class", i)
    # The old stage receives name-based selected skill sums. Project those
    # inputs only for the isolated formula-stage comparison; this is NOT ID
    # resolution or a legacy import. Native Rust consumes the selected ID.
    skill_id = core._stage17_int(loc["row"]["ID"])
    skill_name = loc["base"]["skill_name"]
    output = []
    for key, entries in loc["effect_dict"].items():
        mapping = keys.get(key)
        if mapping is None and key[1] == "%" and skill_name in key[0]:
            for suffix, kind in (("傷害(裝備段)", "skill_equipment"), ("傷害(技能段)", "skill_passive")):
                if suffix in key[0]:
                    mapping = (kind, "skill", skill_id)
                    break
        if mapping is None:
            continue
        kind, selector, index = mapping
        for value, _ in entries:
            if isinstance(value, (int, float)):
                assert abs(value * 10 - round(value * 10)) < 1e-7
                output.append(dict(kind=kind, selector=selector, index=index,
                                   percent=key[1] == "%", tenths=round(value * 10)))
    return output


@contextmanager
def capture(core):
    function = core._stage17_calculate_one
    source, start = inspect.getsourcelines(function)
    def at(prefix):
        matches = [start + i for i, line in enumerate(source) if line.strip().startswith(prefix)]
        assert len(matches) == 1, prefix
        return matches[0]
    lines = {
        at('mastery = 0 if'): "ceil",
        at('final_min = _stage17_int(final_min +'): "before_final",
        at('damage_multiplier = _stage17_number'): "after_special",
        at('final_min = int(final_min * (1 - betel'): "after_target",
        at('if skill_hits < 0:'): "after_betel",
    }
    records = []

    def observed(**kwargs):
        lanes, points = [], {}
        def local(frame, event, arg):
            if event == "line" and frame.f_lineno in lines:
                loc = frame.f_locals
                key = lines[frame.f_lineno]
                if key == "ceil":
                    points[key] = (loc["first"], loc["element_multiplier"], (loc["first_max"], loc["first_min"]))
                else:
                    points[key] = (loc["final_max"], loc["final_min"])
            elif event == "return" and isinstance(arg, dict):
                loc = frame.f_locals
                kind = loc["attack_type"]
                steps = []
                index = 0
                for step in arg["steps"]:
                    stage = STAGES[step["name"]]
                    op = OPS[step["mode"]]
                    if kind == "physical" and stage == "element_multiplier":
                        before, bonus, after = points["ceil"]
                        pair = [lane(b, bonus, b * bonus / 100, a) for b, a in zip(before, after)]
                        op = "element_ceil"
                    else:
                        count = 1 if kind == "d_b" else 2
                        pair = lanes[index:index + count]
                        index += count
                    assert pair[0]["bonus"] == step["value"]
                    steps.append(dict(stage=stage, operation=op, max=pair[0],
                                      min=pair[1] if len(pair) == 2 else None))
                assert index == len(lanes)
                def final_step(stage, op, before, bonus, after):
                    raw = ([v + bonus for v in before] if op == "truncate_add" else
                           [v / bonus for v in before] if op == "split" else
                           [v * bonus for v in before])
                    pair = [lane(b, bonus, r, a) for b, r, a in zip(before, raw, after)]
                    steps.append(dict(stage=stage, operation=op, max=pair[0], min=pair[1]))
                final_step("skill_special_atk", "truncate_add", points["before_final"],
                           loc["skill_special_atk"], points["after_special"])
                final_step("target_multiplier", "truncate_raw", points["after_special"],
                           loc["damage_multiplier"], points["after_target"])
                final_step("betelgeuse", "truncate_raw", points["after_target"],
                           1 - loc["betel"] / 100, points["after_betel"])
                if loc["skill_hits"] < 0:
                    final_step("split_hits", "split", points["after_betel"], arg["times"],
                               (arg["damage_by_hit"], arg["damage_by_hit_min"]))
                expected = {k: arg[k] for k in ("skill_result", "damage_by_hit_min", "damage_by_hit",
                                                "total_damage_min", "total_damage", "times")}
                expected["steps"] = steps
                records.append(dict(
                    label=arg["label"], round=arg["round"],
                    skill=dict(skill_id=core._stage17_int(loc["row"]["ID"]), kind=kind,
                        ranged=loc["base"]["ranged"], delayed_ranged=loc["base"]["delayed_ranged"],
                        skill_cannon=loc["base"]["skill_cannon"], critical_hit=loc["base"]["critical_hit"],
                        formula_result=loc["formula_result"], skill_special_atk=loc["skill_special_atk"],
                        attack_element=loc["attack_element"], skill_hits=loc["skill_hits"]),
                    target_damage=dict(mdefc=core._stage17_number(loc["monster"].get("mdefc", 0)),
                        damage_multiplier_percent=core._stage17_number(loc["monster"].get("damage_multiplier_percent", 100), 100),
                        betelgeuse_reduction_percent=loc["betel"]),
                    special={k: bool(loc["special"].get(k)) for k in SPECIAL},
                    terms=terms(core, loc),
                    enabled={str(k):core._stage17_int(v) for k,v in loc["enabled_levels"].items()},
                    used=[int(k) for k,v in loc["used_levels"].items() if core._stage17_int(v)==1],
                    expected=expected,
                ))
            return local

        def apply_trace(frame, event, arg):
            if event == "return" and arg is not None:
                lanes.append(observe_lane(frame.f_locals, arg))
            return apply_trace

        def trace(frame, event, arg):
            if event != "call":
                return None
            if frame.f_code is function.__code__:
                return local
            if frame.f_code.co_name == "apply_one" and frame.f_back.f_code.co_name == "stage17_apply_stepwise":
                return apply_trace
            return None

        previous = sys.gettrace()
        try:
            sys.settrace(trace)
            return function(**kwargs)
        finally:
            sys.settrace(previous)

    core._stage17_calculate_one = observed
    try:
        yield records
    finally:
        core._stage17_calculate_one = function


def main():
    frozen = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(frozen))
    import ro_core as core
    from attack_reference import capture as capture_base
    from status_reference import create_get
    data_dir = frozen / "data"
    data = core.build_production_core_runtime(data_dir).data
    cases = []
    stats = [103, 114, 83, 119, 127, 71, 93, 20, 10, 91, 37, 41]
    target = {"race": 7, "class": 1, "element": 4, "element_lv": 3, "size": 2,
              "def": 386, "defc": 117, "mdef": 213, "mdefc": 51, "res": 477, "mres": 369, "luk": 55,
              "damage_multiplier_percent": 83.4, "betelgeuse_reduction_percent": 11}
    def add(name, id, weapon, element, *, effects=True, used=(), special=None, enemy=None, override=None):
        row = core.stage17_get_skill_row(data_dir, id)
        ctx = core.CalculationContext()
        ctx.include_job_bonus = False
        ctx.weapon_type_map[4] = weapon
        ctx.weapon_level_map[4] = 5
        ctx.weapon_atk_map[4] = 278
        ctx.weapon_matk_map[4] = 218
        ctx.enabled_skill_levels.update({376:5, 424:3, 355:5, 5449:4})
        ctx.used_skill_levels.update({i:1 for i in used})
        req = SimpleNamespace(get_values=create_get(core, 4254, 275, stats), slots=[SimpleNamespace(slot_id=4, grade=2)],
                               refine_inputs={4: 16})
        e = {}
        if effects:
            entries = [
                ("ATK", "", 430), ("MATK", "", 523), ("ATK%", "%", 29), ("MATK%", "%", 37),
                ("P.ATK", "", 45), ("S.MATK", "", 39), ("C.RATE", "", 12),
                ("箭矢/彈藥ATK", "", 30), ("砲彈ATK", "", 100), ("修煉ATK", "", 31), ("神威ATK", "", 17),
                ("武器體型修正", "%", 100), ("近距離物理傷害", "%", 17), ("遠距離物理傷害", "%", 43),
                ("弓攻擊力", "%", 11), ("爆擊傷害", "%", 51), ("物理命中傷害", "%", 33),
                ("特定魔物物理增傷", "%", 22), ("特定魔物魔法增傷", "%", 28),
                (f"技能【{row['Name']}】傷害(裝備段)", "%", 42), (f"技能【{row['Name']}】傷害(技能段)", "%", 31),
            ]
            for prefix in ("物理", "魔法"):
                entries += [(f"對 {n} 型怪的{prefix}傷害", "%", v) for n,v in (("人形", 29), ("全種族", 13))]
                entries += [(f"對 大型 敵人的{prefix}傷害", "%", 22), (f"對 首領 階級的{prefix}傷害", "%", 39),
                            (f"對 風屬性 對象的{prefix}傷害", "%", 24), (f"對 全屬性 對象的{prefix}傷害", "%", 7)]
                entries += [(f"無視 全種族 型怪的{prefix}防禦", "%", 39), (f"無視 全種族 型怪的{prefix}抗性", "%", 33)]
            entries += [("全屬性 的魔法傷害", "%", 17), ("火屬性 的魔法傷害", "%", 23)]
            for key, unit, value in entries:
                e[(key, unit)] = [(value, "fixture"), (-2, "fixture")]
            e[("武器體型修正", "%")] = [(100, "fixture")]
        # Fixed actual skill rows, including HP branch, delayed bow, split
        # combo, magic and shield. Explicit override is the public frozen input.
        payload = dict(skill_id=id, skill_level=3, monster=enemy or target, attack_element=element,
                       mhp=170000, mhp_now=123456, msp=3500, msp_now=2901,
                       skill_weights={"shield":1000,"weapon":2000,"cart":5000}, special=special or {})
        if override is not None:
            payload["formula_override"] = override
        with capture_base(core) as base, capture(core) as trace:
            result = core.calculate_stage17_damage(request=req, data=data, context=ctx,
                effect_result=SimpleNamespace(legacy_effect_dict=e), data_dir=data_dir, damage=payload)
        assert len(base)==1 and len(trace)==len(result["raw_segments"]), (name,len(trace))
        cases.append(dict(name=name, inputs=base[0]["inputs"], base=base[0]["expected"], segments=trace,
            skill_context=base[0]["skill_context"], formula_source=result["skill"]["formula_source"],
            total_damage=result["total_damage"], total_damage_min=result["total_damage_min"]))
    all_specials = {k: True for k in SPECIAL}
    for id in (379, 14, 2008, 5256, 2261, 2477, 2212, 5415, 6508):
        for weapon in (1,11,16):
            for used in ((), (378,355,434,380,444,425,266)):
                add(f"{id}-{weapon}-{used}", id, weapon, 3, used=used, special=all_specials)
    for element in range(10):
        for kind_id in (379,14):
            add(f"elements-{element}-{kind_id}", kind_id, 1, element,
                enemy={**target, "element":element,"class":0}, special=all_specials)
    for formula in ("0", "-123.5", "123456.25", "floor(MHP_NOW/3)+total_INT/7", "(1+Sklv/3)*100"):
        for id in (379,14,2008,5256):
            add(f"override-{id}-{formula}", id, 1, 3, effects=False, override=formula)
    OUT.mkdir(parents=True,exist_ok=True)
    (OUT/"damage.json").write_text(json.dumps(cases,allow_nan=False,separators=(",",":")),encoding="utf-8")
    print(f"Damage reference: {len(cases)} cases, {sum(len(c['segments']) for c in cases)} segments, "
          f"{sum(len(s['expected']['steps']) for c in cases for s in c['segments'])} steps")

if __name__=="__main__":
    main()
