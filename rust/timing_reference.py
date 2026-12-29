"""Run frozen stage24 against actual Lua effects and selected-level timing."""
import json
from math import isclose
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
FIXTURE = HERE / "fixtures" / "skill_timing.json"


def evaluate(core, runtime, case):
    effect_dict = {}
    ctx = core.CalculationContext()
    for index, script in enumerate(case["scripts"]):
        lines = core.parse_lua_effects_with_variables(
            script, {}, {}, 0, runtime.data.unit_map, runtime.data.size_map,
            runtime.data.effect_map, hide_unrecognized=False, context=ctx,
            dependencies=core.fork_core_dependencies(runtime.core.dependencies),
        )
        core.add_effect_lines(effect_dict, lines, str(index))
    fields = {"fixed_ms": "SkillCastFixedDelay", "variable_ms": "SkillCastStatDelay",
              "global_post_ms": "SkillGlobalPostDelay", "cooldown_ms": "SkillSinglePostDelay"}
    lua = "[SKID.FIXTURE] = {" + ", ".join(
        fields[key] + " = {" + ", ".join(map(str, values)) + "}"
        for key, values in case["base"].items()) + "}"
    name = runtime.data.skill_map[case["skill"]]
    result = core.stage24_calculate_skill_timing_from_effects(
        skill_name=name, skill_code="FIXTURE", skill_level=case["level"],
        lua_text=lua, effect_dict=effect_dict, total_dex=case["dex"], total_int=case["int"],
    )
    if not result["available"]:
        raise ValueError(f"Timing unavailable: {case['name']}")
    modifiers = result["modifiers"]
    selected = result["selected"]
    effects = result["effect_modifiers"]
    return {
        "level": result["level"],
        "fixed_base_ms": selected["fixed_raw_ms"],
        "fixed_flat_delta_ms": modifiers["equip_fixed_ms"],
        "fixed_percent_delta": modifiers["equip_fixed_percent"],
        "fixed_after_flat_ms": selected["fixed_raw_ms"] + modifiers["equip_fixed_ms"],
        "fixed_ms": selected["fixed_ms"],
        "variable_base_ms": selected["variable_raw_ms"],
        "base_stat": modifiers["base_stat"],
        "stat_reduction_percent_rounded": modifiers["stat_cast_reduction_percent"],
        "variable_percent_delta": modifiers["equip_variable_percent"],
        "variable_flat_ms": modifiers["selected_variable_cast_ms"],
        "variable_ms": selected["variable_ms"],
        "global_post_base_ms": selected["global_post_raw_ms"],
        "global_post_percent_delta": effects["global_post_delay_percent"],
        "global_post_multiplier": (100 + effects["global_post_delay_percent"]) / 100,
        "global_post_before_clamp_ms": selected["global_post_raw_ms"] * ((100 + effects["global_post_delay_percent"]) / 100),
        "global_post_ms": selected["global_post_ms"],
        "cooldown_base_ms": selected["cooldown_raw_ms"],
        "cooldown_flat_delta_ms": effects["skill_cooldown_flat_seconds"] * 1000,
        "cooldown_before_clamp_ms": selected["cooldown_raw_ms"] + effects["skill_cooldown_flat_seconds"] * 1000,
        "cooldown_ms": selected["cooldown_ms"],
        "cast_total_ms": result["desktop_runtime"]["cast_total_ms"],
    }


def main():
    root = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(root))
    import ro_core as core

    runtime = core.build_production_core_runtime(root / "data")
    cases = json.loads(FIXTURE.read_text(encoding="utf-8"))
    for case in cases:
        actual = evaluate(core, runtime, case)
        if actual.keys() != case["expected"].keys():
            raise ValueError(f"{case['name']}: timing stage fields differ")
        for name, value in actual.items():
            expected = case["expected"][name]
            if not isclose(value, expected, rel_tol=1e-12, abs_tol=1e-9):
                raise ValueError(f"{case['name']}: {name}: {value!r} != {expected!r}")
    print(f"Verified {len(cases)} frozen stage24 timing cases across all four level arrays")


if __name__ == "__main__":
    main()
