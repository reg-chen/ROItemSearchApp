"""Capture actual frozen Stage17 base-attack operands and outputs.

The synthetic cases stop at the next formula boundary; real anonymous builds
are observed during their existing full frozen calculation. No expected attack
formula is reimplemented here and no legacy fixture is rewritten.
"""
from contextlib import contextmanager
from dataclasses import replace
import inspect
import json
from pathlib import Path
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
OUT = HERE / "target" / "reference"
PARAMS = {
    ("ATK", ""): 41, ("MATK", ""): 200, ("P.ATK", ""): 242,
    ("S.MATK", ""): 243, ("CRI", ""): 52, ("C.RATE", ""): 253,
    ("ATK%", "%"): 207, ("MATK%", "%"): 140,
}


class EndBase(Exception):
    """Development-only stop immediately after frozen base computation."""


@contextmanager
def capture(core, stop=False):
    function = core.calculate_stage17_damage
    source, start = inspect.getsourcelines(function)
    boundary, = (start + i for i, line in enumerate(source)
                 if line.strip().startswith('if _stage17_int(used.get(434, 0))'))
    records = []

    def local(frame, event, arg):
        if event == "line" and frame.f_lineno == boundary:
            records.append(project(core, frame.f_locals))
            if stop:
                raise EndBase
            return None
        return local

    def trace(frame, event, arg):
        return local if event == "call" and frame.f_code is function.__code__ else None

    def observed(**kwargs):
        previous = sys.gettrace()
        try:
            sys.settrace(trace)
            return function(**kwargs)
        finally:
            sys.settrace(previous)

    # Only trace this call, not the entire character/equipment calculation.
    # The real oracle still executes the same frozen function and returns its
    # unmodified result; synthetic tests stop after observing the base stage.
    core.calculate_stage17_damage = observed
    try:
        yield records
    finally:
        core.calculate_stage17_damage = function


def project(core, loc):
    def weapon(hand):
        suffix = hand[0]
        return dict(
            class_=loc["weapon_class"] if hand == "right" else int(
                loc["weapon_type_map"].get(3, loc["weapon_type_map"].get("3", 0))),
            level=loc[f"weapon_{suffix}_level"], refine=loc[f"refine_{suffix}"],
            grade=loc[f"grade_{suffix}"], atk=loc["weapon_r_atk"] if hand == "right" else int(
                loc["weapon_atk_map"].get(3, loc["weapon_atk_map"].get("3", 0))),
            matk=loc[f"weapon_{suffix}_matk"],
        )

    def weapon_input(hand):
        value = weapon(hand)
        value["class"] = value.pop("class_")
        return value

    target = dict(race=loc["target_race"], size=loc["target_size"],
                  element=loc["target_element"],
                  element_level=core._stage17_int(loc["damage"]["monster"].get("element_lv", 1), 1),
                  defc=core._stage17_number(loc["damage"]["monster"].get("defc", 0)),
                  luk=core._stage17_number(loc["monster"].get("luk", 0)))
    target["class"] = loc["target_class"]
    for key in ("def", "mdef", "res", "mres"):
        target[key] = loc["target_" + key]
    inputs = dict(base_level=loc["base_lv"],
                  stats=[loc["variables"]["total_" + name] for name in core.STAGE17_STAT_NAMES],
                  right=weapon_input("right"), left=weapon_input("left"), target=target,
                  attack_element=loc["attack_element"],
                  bypass=dict(half_def=loc["half_bypass_def"] == 1, half_res=loc["half_bypass_res"] == 1))
    used = sorted(int(k) for k, v in loc["used"].items() if core._stage17_int(v) == 1)
    # Translate only the base stage's precisely defined legacy buckets to
    # canonical ID inputs. All other effects remain in the original snapshot.
    keys = {key: ("param", param, None, None) for key, param in PARAMS.items()}
    keys.update({("箭矢/彈藥ATK", ""): ("ammo", None, None, None),
                 ("砲彈ATK", ""): ("cannonball", None, None, None)})
    for race, name in core.STAGE17_RACE_DAMAGE_NAMES.items():
        for kind, prefix, suffix in (("def", "物理", "防禦"), ("mdef", "魔法", "防禦"),
                                     ("res", "物理", "抗性"), ("mres", "魔法", "抗性")):
            keys[(f"無視 {name} 型怪的{prefix}{suffix}", "%")] = (kind, None, "race", race)
        keys[(f"對 {name} 型怪的CRI", "")] = ("race_cri", None, "race", race)
    for class_id, name in enumerate(core.STAGE17_CLASS_DEF_NAMES):
        for kind, prefix in (("def", "物理"), ("mdef", "魔法")):
            keys[(f"無視 {name} 階級的{prefix}防禦", "%")] = (kind, None, "class", class_id)
    terms = []
    for key, (kind, param, selector, index) in keys.items():
        for value, _ in loc["effect_dict"].get(key, []):
            if not isinstance(value, (int, float)):
                continue
            assert abs(value * 10 - round(value * 10)) < 1e-7, (kind, param, value)
            terms.append(dict(kind=kind, param=param, selector=selector, index=index,
                              percent=key[1] == "%", tenths=round(value * 10)))
    expected = {key: loc[key] for key in (
        "total_patk", "total_smatk", "atk_armor", "matk_armor", "atk_percent", "matk_percent",
        "ammo_atk", "weapon_base_min", "weapon_base_max", "refine_weapon_min", "refine_weapon_max",
        "weapon_penalty", "refine_ammo_min", "refine_ammo_max", "edp", "magnum",
        "special_atk_min", "special_atk_max", "investigate", "target_defc", "weapon_back_min",
        "weapon_back_max", "natk", "fatk", "front_element", "front_atk", "race_cri", "effective_cri",
        "matkf", "magic_min_raw", "magic_max_raw", "magic_power_lv", "magic_min", "magic_max")}
    expected.update(cannonball_atk=loc["cannonball"], stat_cri=loc["stat_CRI"], equip_cri=loc["eq_CRI"],
                    total_crate=loc["base"]["total_crate"])
    expected["right_refine"] = dict(zip(("attack", "trait_attack", "variance", "variance_min"),
        (loc["atk_refine"], loc["patk_refine"], loc["refine_over_atk"], loc["refine_over_atk_min"])))
    expected["left_refine"] = dict(zip(("attack", "trait_attack", "variance", "variance_min"),
        (loc["_atk_refine_l"], loc["patk_refine_l"], loc["_roal"], loc["_roalm"])))
    expected["defense"] = {key: loc["defense_factors"][key] for key in (
        "def_reduction", "mdef_reduction", "res_reduction", "mres_reduction",
        "def_multiplier", "mdef_multiplier", "res_multiplier", "mres_multiplier", "target_defc")}
    # Numeric formula variables only, not localized text or arbitrary notes.
    return dict(inputs=inputs, used=used, terms=terms, perfect_size=loc["ignore_size"] >= 100,
                expected=expected, skill_context=dict(skill_id=loc["skill_id"],
                    formula_override=core._stage17_text(loc["damage"].get("formula_override")),
                    variables={k:v for k,v in loc["variables"].items() if isinstance(v,(int,float))}))


def main():
    frozen = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(frozen))
    import ro_core as core
    from status_reference import create_get
    data_dir = frozen / "data"
    runtime = core.build_production_core_runtime(data_dir)
    data = runtime.data
    refines = []
    for level in range(7):
        for refine in range(-1, 21):
            for grade in range(6):
                physical = core.stage17_calc_weapon_refine_atk(level, refine, grade)
                magical = core.stage17_calc_weapon_refine_matk(level, refine, grade)
                assert physical == magical
                refines.append([level, refine, grade, *physical])
    elements = [[a, d, level, core.stage17_get_damage_multiplier(a, d, level)]
                for a in range(10) for d in range(10) for level in range(1, 5)]
    sizes = [[weapon, size, core.stage17_get_size_penalty(weapon, size)]
             for weapon in range(25) for size in range(4)]
    stats = [103, 114, 83, 119, 127, 71, 93, 20, 10, 91, 37, 41]
    effects = {key: [(value, "fixture"), (-2, "fixture")] for key, value in zip(
        PARAMS, [431, 523, 45, 39, 31, 12, 29, 37])}
    effects.update({("箭矢/彈藥ATK", ""): [(30, "fixture")],
                    ("砲彈ATK", ""): [(100, "fixture")],
                    ("對 全種族 型怪的CRI", ""): [(3.1, "fixture"), (-0.2, "fixture")],
                    ("對 人形 型怪的CRI", ""): [(4.8, "fixture")]})
    for kind, prefix, suffix in (("def", "物理", "防禦"), ("mdef", "魔法", "防禦"),
                                 ("res", "物理", "抗性"), ("mres", "魔法", "抗性")):
        effects[(f"無視 人形 型怪的{prefix}{suffix}", "%")] = [(19, "fixture"), (-3, "fixture")]
        effects[(f"無視 全種族 型怪的{prefix}{suffix}", "%")] = [(38, "fixture")]
        if kind in ("def", "mdef"):
            effects[(f"無視 首領 階級的{prefix}{suffix}", "%")] = [(17, "fixture")]
    target = {"race": 7, "class": 1, "element": 4, "element_lv": 3, "size": 2,
              "def": 386, "defc": 117, "mdef": 213, "res": 477, "mres": 369, "luk": 55}
    cases = []

    def add(name, weapon=1, lv=4, refine=15, grade=0, left=None, skills=(), terms=effects,
            enemy=None, skill_id=379, base=stats, level=275, element=3):
        ctx = core.CalculationContext()
        ctx.include_job_bonus = False
        ctx.weapon_type_map[4] = weapon
        ctx.weapon_level_map[4] = lv
        ctx.weapon_atk_map[4] = 278 if lv else 0
        ctx.weapon_matk_map[4] = 218 if lv else 0
        ctx.used_skill_levels.update({i: 1 for i in skills})
        slots = [SimpleNamespace(slot_id=4, grade=grade)]
        ref = {4: refine}
        if left:
            left_lv, left_ref, left_grade = left
            ctx.weapon_type_map[3] = 1
            ctx.weapon_level_map[3] = left_lv
            ctx.weapon_atk_map[3] = 119
            ctx.weapon_matk_map[3] = 131
            slots.append(SimpleNamespace(slot_id=3, grade=left_grade))
            ref[3] = left_ref
        req = SimpleNamespace(get_values=create_get(core, 4254, level, base), slots=slots, refine_inputs=ref)
        with capture(core, stop=True) as records:
            try:
                core.calculate_stage17_damage(request=req, data=data, context=ctx,
                    effect_result=SimpleNamespace(legacy_effect_dict=terms), data_dir=data_dir,
                    damage=dict(skill_id=skill_id, monster=enemy if enemy is not None else target, attack_element=element))
            except EndBase:
                pass
        assert len(records) == 1, name
        cases.append({"name": name, "case": records[0]})

    for weapon in range(24):
        for size in range(3):
            add(f"weapon-{weapon}-size-{size}", weapon=weapon, enemy={**target, "size": size},
                lv=0 if weapon == 0 else 4, refine=0 if weapon == 0 else 15)
    for lv in range(1, 6):
        for refine in (0, 1, 4, 7, 8, 15, 16, 20):
            for grade in (0, 2, 4):
                add(f"refine-{lv}-{refine}-{grade}", lv=lv, refine=refine, grade=grade,
                    left=(lv, refine, grade), skill_id=14)
    for used in ((), (114,), (3018,), (378,), (7,), (378, 7), (266,), (425,), (2206,), (366,),
                 (114, 3018, 378, 7, 266, 425, 2206, 366)):
        for skill in (379, 14, 2029, 2261):
            add(f"branch-{used}-{skill}", skills=used, skill_id=skill, lv=5, grade=1,
                left=(4, 16, 0), terms={**effects, ("武器體型修正", "%"): [(100, "fixture")]})
    for element_lv in (0, 1, 4, 5):
        for el in range(10):
            add(f"element-{el}-{element_lv}", skills=(378, 7, 425),
                enemy={**target, "element": el, "element_lv": element_lv}, element=el)
    for value in (-500, -99, 0, 99, 100, 101):
        for reduction in (-5, 0, 49, 50, 51, 99, 100, 150):
            if value < 0:
                # Pick nonnegative resistance to avoid undefined denominator;
                # signed defense and signed ignore remain deliberately tested.
                enemy = {**target, "def": value, "mdef": value, "res": 0, "mres": 0}
            else:
                enemy = {**target, "def": value, "mdef": value, "res": value, "mres": value}
            terms = {key: [(reduction, "fixture")] for key in effects if key[0].startswith("無視 全種族")}
            add(f"defense-{value}-{reduction}", enemy=enemy, terms=terms, skills=(266,))
    for base in ([0]*12, [-1]*12, [1,2,3,4,5,6,7,8,9,10,11,12]):
        add(f"stats-{base}", base=base, level=1, terms={}, lv=0, refine=0)
    # Integrated Stat/script/context ingress, independent from projection.
    blocks = {
        1: 'Type = "armor", Stat = {20,0,5,7,0,10,0,750,50,3,1}\nCombiitem = {6}\nOnStartEquip = function()\nAddExtParam(1,41,100)\nAddExtParam(1,200,200)\nend',
        2: 'Type = "Mweapon", Stat = {3,1,286,210,0,0,0,10,12,0,5}\nCombiitem = {6}\nOnStartEquip = function()\nAddExtParam(1,242,17)\nAddExtParam(1,243,23)\nend',
        3: 'Type = "Mweapon", Stat = {0,2,119,131,0,0,0,0,0,0,4}\nOnStartEquip = function()\nAddExtParam(1,207,12)\nend',
        4: 'Type = "ammo", Stat = {3,30}',
        5: 'Type = "Cannonball", Stat = {0,100}',
        6: 'Item = {1,2}\nOnStartEquip = function()\nAddExtParam(1,41,37)\nPerfectDamage(1)\nend',
        7: 'OnStartEquip = function()\nAddExtParam(1,200,11)\nend',
    }
    sdata = replace(data, equipment_data=blocks,
                    parsed_items={i: {"name": f"attack-fixture-{i}"} for i in blocks if i != 6},
                    skill_entries={}, skill_buffs=None, skillbuff_text="")
    integrated = []
    for left in (False, True):
        for projectile in (None, 4, 5):
            ctx = core.CalculationContext()
            ctx.include_job_bonus = True
            values = create_get(core, 4254, 275, stats)
            gear = [dict(slot=2, item=1, cards=[7, 7], refine=0, grade=0),
                    dict(slot=4, item=2, cards=[], refine=16, grade=2)]
            if left:
                gear.append(dict(slot=3, item=3, cards=[], refine=15, grade=0))
            if projectile:
                gear.append(dict(slot=110, item=projectile, cards=[], refine=0, grade=0))
            parts = {2: "鎧甲", 4: "右手(武器)", 3: "左手(盾牌)", 110: "箭矢/彈藥"}
            req = core.EquipmentEffectRequest(get_values=values, ignore_slot_restrictions=True,
                refine_inputs={g["slot"]:g["refine"] for g in gear},
                slots=[core.EquipmentSlotInput(parts[g["slot"]], g["slot"], f"attack-fixture-{g['item']}",
                       grade=g["grade"], cards=[f"attack-fixture-{i}" for i in g["cards"]]) for g in gear])
            dependencies = core.fork_core_dependencies(runtime.core.dependencies)
            core.precompute_base_equipment_stats(req, sdata, context=ctx, dependencies=dependencies)
            result = core.calculate_equipment_effects(req, sdata, context=ctx, dependencies=dependencies)
            with capture(core, stop=True) as records:
                try:
                    core.calculate_stage17_damage(request=req, data=sdata, context=ctx,
                        effect_result=result, data_dir=data_dir,
                        damage=dict(skill_id=379, monster=target, attack_element=3))
                except EndBase:
                    pass
            assert len(records) == 1
            integrated.append(dict(name=f"gear-{left}-{projectile}", gear=gear, base=stats, case=records[0]))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "attack.json").write_text(json.dumps(dict(refines=refines, elements=elements, sizes=sizes,
        cases=cases, blocks=blocks, integrated=integrated), allow_nan=False, separators=(",", ":")), encoding="utf-8")
    print(f"Attack reference: {len(refines)} refinements, {len(elements)} element and {len(sizes)} size rows, "
          f"{len(cases)} synthetic base stages, {len(integrated)} equipment stages")


if __name__ == "__main__":
    main()
