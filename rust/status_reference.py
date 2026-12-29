"""Frozen stage20/25 status oracle, including intermediate calculation locals.

Synthetic cases cover the full job/weapon census and stage boundary values.
Real cases use the frozen existing numeric projection, not a fixture converted
to a native Rust build in lieu of the future legacy adapter.
"""
from dataclasses import replace
import json
from math import sqrt
from pathlib import Path
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
OUT = HERE / "target" / "reference"
PARAMETERS = [
    ("MHP", "", 109), ("MSP", "", 110), ("MHP%", "%", 111), ("MSP%", "%", 112),
    ("(2轉以下)攻擊後延遲", "%", 301), ("(2轉以下)ASPD", "", 302),
    ("攻擊後延遲", "%", 167), ("ASPD", "", 54),
]
ERRORS = {
    "未選擇職業或該職業不支援此武器。": "MissingJob",
    "該職業不支援此武器。": "UnsupportedWeapon",
    "該職業不支援雙刀武器。": "UnsupportedDualWeapons",
    "基礎ASPD <= 0": "NonPositiveBase",
    "雙刀基礎ASPD <= 0": "NonPositiveDualBase",
    "math domain error": "InvalidNumericInput",
}


def observe(core, data, data_dir, get_values, context, effect_dict, settings):
    # Capture the actual local operands and operation boundaries of the frozen
    # functions, rather than deriving expected results from Rust.
    observed = {}
    names = {"stage20_calculate_hpsp_values", "stage20_calc_aspd"}
    def trace(frame, event, arg):
        if frame.f_code.co_name in names:
            if event == "return":
                observed[frame.f_code.co_name] = dict(frame.f_locals)
            return trace
        return None
    previous = sys.gettrace()
    try:
        sys.settrace(trace)
        result = core.stage20_calculate_status(
            request=SimpleNamespace(get_values=get_values), data=data, context=context,
            effect_result=SimpleNamespace(legacy_effect_dict=effect_dict),
            data_dir=data_dir, settings=settings,
        )
    finally:
        sys.settrace(previous)
    return result, observed


def status_projection(result, observed):
    h = result["hpsp"]
    pool_loc = observed["stage20_calculate_hpsp_values"]
    def pool(kind, stat):
        job_base, manual = h[f"job_base_{kind}"], h[f"m{kind}_input"]
        adjusted = h[f"adjusted_m{kind}_input"]
        flat, pct = h[f"{kind}_flat"], h[f"{kind}_percent_bonus"]
        scaled = pool_loc[f"{kind}_flat_scaled"]
        mult, pmult = pool_loc[f"{kind}_multiplier"], pool_loc[f"{kind}_percent_multiplier"]
        return {
            "job_base": job_base, "base_stat": result["stats"][f"base_{stat}"],
            "total_stat": result["stats"][f"total_{stat}"],
            "manual_input": manual, "adjusted_manual": adjusted,
            "logout_stat_multiplier": 1 + result["stats"][f"base_{stat}"] / 100,
            "flat": flat, "percent_bonus": pct, "flat_scaled": scaled,
            "stat_multiplier": mult, "percent_multiplier": pmult,
            "job_max_before_trunc": job_base * mult * pmult + scaled,
            "manual_max_before_trunc": adjusted * mult * pmult + scaled,
            "job_max": pool_loc[f"job_max_{kind}"], "manual_max": pool_loc[f"user_max_{kind}"],
            "maximum": h[f"m{kind}"], "current_percent": h[f"{kind}_current_percent"],
            "current": h[f"m{kind}_now"],
            "source": {"job_table": "JobTable", "manual_base": "ManualBase",
                       "manual_logout": "ManualLogout"}[h[f"source_{kind}"]],
        }
    a = result["aspd"]
    if a["supported"]:
        loc = observed["stage20_calc_aspd"]
        dual = a["mode"] == "dual"
        base_right = loc["base_r"] if dual else loc["base"]
        base_left = loc["base_l"] if dual else None
        stat_term = (sqrt(loc["agi"] * 10.01 + loc["dex"] * 11 / 60) * 1.04518
                     if dual else loc["stat_term"])
        aspd = {"Ok": {
            "base_right": base_right, "base_left": base_left, "stat_term": stat_term,
            "shield_penalty": 0 if dual else loc["shield_penalty"], "base_aspd": loc["aspd"],
            "cat1_rate_input": a["cat1_rate"], "cat1_rate": loc["cat1_rate"],
            "cat1_flat": a["cat1_flat"], "cat2_rate_input": a["cat2_rate"],
            "cat2_rate": loc["cat2_rate"], "cat2_flat": a["cat2_flat"],
            "after_cat1": loc["aspd_1"], "after_cat2": loc["aspd_2"], "rounded": a["value"],
            "capped_int": min(193, int(a["value"])), "attacks_per_second": a["attacks_per_second"],
        }}
    else:
        aspd = {"Err": ERRORS[a["message"]]}
    fields = ("total_dex", "total_int", "int_part", "target", "score", "gap",
              "reached", "needed_dex", "needed_int", "excess")
    return {"hp": pool("hp", "vit"), "sp": pool("sp", "int"),
            "aspd": aspd, "no_cast": {k: result["no_cast"][k] for k in fields}}


def project_case(core, data, data_dir, name, get_values, context, effects, settings, base_equip=None):
    result, observed = observe(core, data, data_dir, get_values, context, effects, settings)
    a, h = result["aspd"], result["hpsp"]
    job = result["job"]["job_id"]
    job_row = data.job_dict.get(job, {})
    bonuses = job_row.get("TJobMaxPoint", []) if context.include_job_bonus else []
    breakdown = core.calculate_stat_breakdown(get_values=get_values, job_bonus=bonuses,
                                               effect_dict=effects, integer_effects=True)
    hands = {"right": a["right_weapon_type"], "left": (
        {"Weapon": a["left_weapon_type"]} if a["mode"] == "dual" else
        "Shield" if a["has_shield"] else "Empty")}
    terms = []
    for label, unit, param in PARAMETERS:
        for raw, _ in effects.get((label, unit), []):
            value = float(raw)
            assert value == int(value), (name, label, "unexpected fractional status ingress")
            terms.append({"id": param, "percent": unit == "%", "value": int(value)})
    case = {
        "name": name,
        "inputs": {"job_id": job, "base_level": result["job"]["base_lv"],
                   "hp": {"manual": h["mhp_input"], "current_percent": settings.get("hp_percent", 100)},
                   "sp": {"manual": h["msp_input"], "current_percent": settings.get("sp_percent", 100)},
                   "use_logout_values": h["use_logout_values"]},
        "hands": hands,
        "base": [breakdown[s]["base"] for s in core.BASE_STAT_NAMES],
        "job": [breakdown[s]["job"] for s in core.BASE_STAT_NAMES],
        "equip": [breakdown[s]["equip"] for s in core.BASE_STAT_NAMES],
        "base_equip": base_equip or [0] * 12,
        "terms": terms, "expected": status_projection(result, observed),
    }
    return case, result


def create_get(core, job, level, stats):
    return {19: job, 11: level, **{core.BASE_STAT_GIDS[name]: value
                                for name, value in zip(core.BASE_STAT_NAMES, stats)}}


def main():
    frozen = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(frozen))
    import ro_core as core

    data_dir = frozen / "data"
    hpsp, aspd = core.stage20_load_job_status_tables(data_dir)
    rows = [{"id": job, "hp": hpsp.get(job, {}).get("HP", []),
             "sp": hpsp.get(job, {}).get("SP", []),
             "weapon_aspd": {str(k): v for k, v in aspd.get(job, {}).items()}}
            for job in sorted(set(hpsp) | set(aspd))]
    assert rows == json.loads((HERE / "data" / "json" / "job_status.json").read_text(encoding="utf-8"))
    runtime = core.build_production_core_runtime(data_dir)
    data = runtime.data
    synthetic = []
    base = [70, 113, 85, 113, 121, 60, 10, 10, 10, 10, 10, 10]

    def add(name, job, level, right, left, stats=base, effects=None, settings=None, include=True):
        ctx = core.CalculationContext()
        ctx.include_job_bonus = include
        ctx.weapon_type_map[4] = right
        if left == "shield":
            ctx.armor_weapon_map[3] = "armor"
        elif isinstance(left, int):
            ctx.armor_weapon_map[3] = "Mweapon"
            ctx.weapon_type_map[3] = left
        values = create_get(core, job, level, stats)
        case, _ = project_case(core, data, data_dir, name, values, ctx,
                               effects or {}, settings or {})
        synthetic.append(case)

    # Exhaust every job/weapon table cell, excluding the shield modifier row.
    for job, table in sorted(aspd.items()):
        for weapon in sorted(set(table) - {50}):
            for offhand in (None, "shield"):
                add(f"job-{job}-weapon-{weapon}-shield-{bool(offhand)}",
                    job, 201 + (weapon % 75), weapon, offhand)
    add("unknown-job", 0, 275, 0, None)
    add("unavailable-aspd-job", 4355, 275, 0, None)
    add("unsupported-weapon", 4252, 200, 999, None)
    add("unsupported-dual", 4254, 276, 1, 999)
    add("dual-daggers", 4254, 275, 1, 1)
    add("dual-mixed", 4254, 275, 1, 2)
    # Both categories plus exact 1 and negative rate handling; HP/SP input
    # choices and current percentage clamp. Source ordering is retained.
    effects = {("MHP", ""): [(77, "a"), (-8, "b")], ("MSP", ""): [(123, "a")],
               ("MHP%", "%"): [(11, "a"), (7, "b")], ("MSP%", "%"): [(-15, "a")],
               ("(2轉以下)攻擊後延遲", "%"): [(-13, "a"), (-7, "b")],
               ("(2轉以下)ASPD", ""): [(2, "a")], ("攻擊後延遲", "%"): [(-42, "a"), (-8, "b")],
               ("ASPD", ""): [(7, "a")], ("AGI", ""): [(10, "a")],
               ("DEX", ""): [(33, "a")], ("INT", ""): [(31, "a")], ("VIT", ""): [(12, "a")]}
    add("pool-table-and-dual-rates", 4254, 275, 1, 2, effects=effects,
        settings={"hp_percent": 17, "sp_percent": 65})
    add("pool-manual-base", 4254, 275, 1, "shield", effects=effects,
        settings={"mhp_input": 123456, "msp_input": 5432, "hp_percent": -1, "sp_percent": 103}, include=False)
    add("pool-manual-logout-ceil", 4254, 275, 1, None, effects=effects,
        settings={"mhp_input": 100001, "msp_input": 3333, "use_logout_hpsp": True,
                  "hp_percent": 31, "sp_percent": 99})
    add("pool-mixed-manual-and-table", 4254, 201, 1, None, effects=effects,
        settings={"mhp_input": 100001, "msp_input": 0, "use_logout_hpsp": True})
    add("negative-rate-legacy", 4254, 275, 1, None,
        effects={("攻擊後延遲", "%"): [(3, "fixture")]})
    add("exact-one-rate-legacy", 4254, 275, 1, None,
        effects={("攻擊後延遲", "%"): [(-1, "fixture")]})
    for dex, intelligence in ((214, 101), (215, 101), (216, 101), (265, -1)):
        stats = base.copy()
        stats[3], stats[4] = intelligence, dex
        add(f"no-cast-{dex}-{intelligence}", 0, 0, 0, None, stats=stats, include=False)
    # Full frozen equipment ingress with static HP/SP, duplicate attachments,
    # a set, raw typed metadata and real lowered opcodes.
    blocks = {
        1: 'Type = "armor", Stat = {20,0,5,7,0,10,0,750,50,3,1}\nCombiitem = {5}\nOnStartEquip = function()\nAddExtParam(1,111,11)\nSubExtParam(1,112,7)\nAddExtParam(1,167,10)\nend',
        2: 'Type = "Mweapon", Stat = {0,1,200,30,0,0,0,10,12,0,4}\nCombiitem = {5}\nOnStartEquip = function()\nAddExtParam(1,301,17)\nAddExtParam(1,302,2)\nend',
        3: 'Type = "armor", Stat = {15,0,0,0,0,0,0,200,10,1,1}\nOnStartEquip = function()\nAddExtParam(1,54,3)\nend',
        4: 'OnStartEquip = function()\nAddExtParam(1,109,100)\nAddExtParam(1,110,5)\nAddExtParam(1,167,4)\nend',
        5: 'Item = {1,2}\nOnStartEquip = function()\nAddExtParam(1,109,250)\nAddExtParam(1,111,5)\nend',
        6: 'Type = "Mweapon", Stat = {0,2,200,0,0,0,0,0,0,0,4}\nOnStartEquip = function()\nAddExtParam(1,54,3)\nend',
    }
    sdata = replace(data, equipment_data=blocks,
                    parsed_items={i: {"name": f"status-fixture-{i}"} for i in blocks if i != 5},
                    skill_entries={}, skill_buffs=None, skillbuff_text="")
    integrated = []
    for left in (None, 3, 6):
        for include in (False, True):
            ctx = core.CalculationContext()
            ctx.include_job_bonus = include
            values = create_get(core, 4254, 275, base)
            gear = [{"slot": 2, "item": 1, "cards": [4, 4]},
                    {"slot": 4, "item": 2, "cards": []}]
            if left:
                gear.append({"slot": 3, "item": left, "cards": []})
            parts = {2: "鎧甲", 4: "右手(武器)", 3: "左手(盾牌)"}
            req = core.EquipmentEffectRequest(get_values=values, ignore_slot_restrictions=True,
                slots=[core.EquipmentSlotInput(parts[g["slot"]], g["slot"], f"status-fixture-{g['item']}",
                                               cards=[f"status-fixture-{i}" for i in g["cards"]]) for g in gear])
            dependencies = core.fork_core_dependencies(runtime.core.dependencies)
            initial = core.precompute_base_equipment_stats(req, sdata, context=ctx, dependencies=dependencies)
            result = core.calculate_equipment_effects(req, sdata, context=ctx, dependencies=dependencies)
            case, _ = project_case(core, sdata, data_dir, f"gear-{left}-{include}", values, ctx,
                result.legacy_effect_dict, {"hp_percent": 37, "sp_percent": 88},
                [initial.base_equipment_stats[n] for n in core.BASE_STAT_NAMES])
            integrated.append({"case": case, "gear": gear, "include_job_bonus": include})

    # Keep the full reference's real inputs/results intact. Projection tests
    # this formula stage only, not Rust legacy import or complete builds.
    real = []
    for row in json.loads((OUT / "real-builds.json").read_text(encoding="utf-8"))["cases"]:
        if row["outcome"] == "slot_rejected":
            continue
        old = row["status"]
        summary = row["stats"]["stats"]
        effects = {(label, unit): [(value, "frozen") for value in vals]
                   for label, unit, vals in row["numeric_effects"]}
        ctx = core.CalculationContext()
        job = old["job"]["job_id"]
        bonuses = [summary[n]["job"] for n in core.BASE_STAT_NAMES]
        ctx.include_job_bonus = bonuses == data.job_dict[job]["TJobMaxPoint"]
        assert ctx.include_job_bonus or not any(bonuses), row["case"]
        a, h = old["aspd"], old["hpsp"]
        ctx.weapon_type_map.update({4: a["right_weapon_type"], 3: a["left_weapon_type"]})
        if a["mode"] == "dual":
            ctx.armor_weapon_map[3] = "Mweapon"
        elif a["has_shield"]:
            ctx.armor_weapon_map[3] = "armor"
        get_values = create_get(core, job, old["job"]["base_lv"], [summary[n]["base"] for n in core.BASE_STAT_NAMES])
        settings = {"mhp_input": h["mhp_input"], "msp_input": h["msp_input"],
                    "use_logout_hpsp": h["use_logout_values"], "hp_percent": h["hp_current_percent"],
                    "sp_percent": h["sp_current_percent"]}
        case, again = project_case(core, data, data_dir, row["case"], get_values, ctx, effects, settings,
                                   [summary[n]["base_equip"] for n in core.BASE_STAT_NAMES])
        for key in ("hpsp", "aspd", "no_cast", "stats"):
            assert again[key] == old[key], (row["case"], key)
        real.append(case)

    # Every fourth-job HP/SP level, plus both out-of-table boundaries.
    pools = [[job, level, *( [row["HP"][level-201], row["SP"][level-201]]
                            if 201 <= level <= 275 else [0, 0])]
             for job, row in sorted(hpsp.items()) for level in range(200, 277)]
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "status.json").write_text(json.dumps({
        "synthetic": synthetic, "real": real, "integrated": integrated, "blocks": blocks,
        "pools": pools,
    }, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"Status reference: {len(synthetic)} synthetic, {len(real)} real projections, "
          f"{len(integrated)} equipment stages, {len(pools)} HP/SP level rows")


if __name__ == "__main__":
    main()
