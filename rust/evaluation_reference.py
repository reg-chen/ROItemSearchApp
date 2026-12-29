"""Instrument the frozen parser for a source-level differential census.

Only the reference job uses legacy display labels. The frozen implementation is
not edited; instrumentation records its actual branch/assignment/output/state
events and probes raw call operands immediately before dispatch.
"""
import inspect
import json
import re
from decimal import Decimal
from pathlib import Path

from evaluation_domains import (
    MAX_PER_SCRIPT, MAX_TOTAL, candidates, dependency_expressions, domain_size,
    mutate, source_lines,
)


HOOK = re.compile(r"^OnStartEquip\s*=\s*function\s*\(\s*\)\s*$")
CALL = re.compile(r"(\w+)\s*\((.*)\)\s*$")
SCALAR = re.compile(r"\s([+-]?)(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*(%|秒)?$")


def script_body(block):
    start = None
    depth = 0
    lines = block.splitlines()
    for index, raw in enumerate(lines):
        line = raw.split("--", 1)[0].strip()
        if start is None:
            if HOOK.fullmatch(line):
                start = index + 1
            continue
        if line.rstrip(",").strip() == "end":
            if depth == 0:
                return start, "\n".join(lines[start:index])
            depth -= 1
        elif re.match(r"if\s", line):
            depth += 1
    if start is not None:
        raise ValueError("unclosed frozen equipment hook")
    return 0, ""


def instrument(core, trace):
    source = inspect.getsource(core.parse_lua_effects_with_variables)
    # Match exact anchors, not approximate line numbers. Fail closed if frozen
    # source changes. All inserted calls only record observations.
    def one(old, new):
        nonlocal source
        if source.count(old) != 1:
            raise ValueError(f"reference instrumentation anchor changed: {old!r}")
        source = source.replace(old, new)

    one("    results = []\n", "    results = _trace_results(lambda: _trace_line)\n")
    one("\n    for line in lines:\n", "\n    for _trace_line, line in enumerate(lines, 1):\n")
    anchor = "condition_met, normalized_expr, err = eval_condition_expr(expr)"
    if source.count(anchor) != 2:
        raise ValueError("condition anchors changed")
    source = source.replace(anchor, anchor + "\n            _trace_condition(_trace_line, condition_met, err)")
    one("                value = safe_eval_expr(expr, variables, get_values, refine_inputs, grade)\n",
        "                value = safe_eval_expr(expr, variables, get_values, refine_inputs, grade)\n"
        "                _trace_assignment(_trace_line, value)\n")
    one("        # 1. EnableSkill(skill_id, level)\n",
        "        if condition_met:\n"
        "            _trace_call(_trace_line, line, split_lua_args, safe_eval_expr, variables, get_values, refine_inputs, grade)\n"
        "        # 1. EnableSkill(skill_id, level)\n")
    for anchor, value in (
        ("equipment_temp_values[index] = value", '["temporary", index, value]'),
        ("context.enabled_skill_levels[skill_id] = level", '["grant", skill_id, level]'),
        ("context.used_skill_levels[skill_id] = True", '["use", skill_id]'),
        ("skill_delay_accum[skill_name] = skill_delay_accum.get(skill_name, 0) + delta", '["cooldown", int(skill_id), delta]'),
    ):
        pattern = re.compile(r"^( +)" + re.escape(anchor) + r"[^\n]*$", re.M)
        source, count = pattern.subn(lambda m: m[0] + "\n" + m[1] + f"_trace_state(_trace_line, {value})", source)
        if count != 1:
            raise ValueError(f"state anchor changed: {anchor}")
    one("    for skill_name, level in granted_skill_levels.items():\n",
        "    _trace_line = 0  # post-loop combined results are not per-line effects\n"
        "    for skill_name, level in granted_skill_levels.items():\n")
    env = dict(vars(core))
    env.update(
        _trace_results=trace.results,
        _trace_condition=trace.condition,
        _trace_assignment=trace.assignment,
        _trace_call=trace.call,
        _trace_state=trace.state,
    )
    exec(compile(source, inspect.getsourcefile(core.parse_lua_effects_with_variables), "exec"), env)
    return env["parse_lua_effects_with_variables"]


class Trace:
    def reset(self, offset):
        self.offset = offset
        self.steps = {}

    def condition(self, line, decision, error):
        self.steps[line] = {"kind": "condition", "value": decision if error is None else None}

    def assignment(self, line, value):
        self.steps[line] = {"kind": "assignment", "value": value if isinstance(value, int) else None}

    def call(self, line, text, split, evaluate, variables, get_values, refine, grade):
        match = CALL.fullmatch(text)
        if match is None:
            return
        args = []
        for arg in split(match[2]):
            # Unambiguous decimal integer literals are exactly their value.
            # Other operands go through the same frozen evaluator.
            value = int(arg) if re.fullmatch(r"0|[1-9]\d*", arg) else evaluate(arg, variables, get_values, refine, grade)
            args.append(value if isinstance(value, int) else None)
        self.steps[line] = {"kind": "call", "opcode": match[1], "value": args,
                            "output": [], "state": []}

    def state(self, line, value):
        self.steps[line]["state"].append(value)

    def results(self, line_number):
        trace = self

        class Results(list):
            def append(self, value):
                super().append(value)
                step = trace.steps.get(line_number())
                if step is not None and step["kind"] == "call":
                    step["output"].append(value)

        return Results()

    def export(self):
        rows = []
        for line, step in self.steps.items():
            step["line"] = self.offset + line
            if step["kind"] == "call":
                scalars = []
                for output in step["output"]:
                    match = SCALAR.search(output)
                    if match:
                        value = Decimal(match[2]) * (-1 if match[1] == "-" else 1) * 1000
                        # Keep exact thousandths; do not silently round an oracle output.
                        if value != value.to_integral_value():
                            raise ValueError(f"nonintegral scaled oracle scalar: {output}")
                        scalars.append([match[3] or "", int(value)])
                step["scalars"] = scalars
            rows.append(step)
        return rows


def profiles_for(scripts):
    # Synthetic contexts deliberately cover differing thresholds. They are not
    # claimed to be valid or complete character builds or every possible branch.
    corpus = "\n".join(body for _, body in scripts.values())
    get_ids = sorted({int(n) for n in re.findall(r"\bget\((\d+)\)", corpus)})
    skill_ids = sorted({int(n) for n in re.findall(r"(?:GetSkillLevel|GUSklv)\(\s*(\d+)\s*\)", corpus)})
    slots = sorted({3, 4, 10, *map(int, re.findall(
        r"(?:GetRefineLevel|GetEquipGradeLevel|GetEquipArmorLv|GetEquipWeaponLv|GetWeaponClass|GetItemIDLocation)\(\s*(\d+)\s*\)", corpus))})
    item_candidates = {}
    for slot, item in re.findall(r"GetItemIDLocation\((\d+)\)\s*==\s*(\d+)", corpus):
        item_candidates.setdefault(int(slot), set()).add(int(item))
    result = []
    for index, (name, slot, refine, grade, skills, jobs) in enumerate([
        ("zero", 4, 0, 0, 0, [0]),
        ("mid", 10, 9, 2, 3, [0, 1, 7, 4008]),
        ("expanded", 4, 12, 4, 5, [0, 23, 4307]),
        ("high", 3, 15, 4, 10, [4218]),
    ]):
        variables = {"target_element": index, "skill_focus_AGI": index * 20, "skill_focus_DEX": index * 30,
                     "premium_pc_cafe": int(index >= 2)}
        for stat in ("STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT"):
            for prefix, value in (("base", index * 40), ("job", index * 5), ("equip", index * 10),
                                  ("base_equip", index * 50), ("total", index * 55)):
                variables[f"{prefix}_{stat}"] = value
        result.append(dict(name=name, current_slot=slot,
                           get_values={key: (0 if index == 0 else index * 40 + key % 17) for key in get_ids},
                           refine={key: refine for key in slots}, grade={key: grade for key in slots},
                           slot_grades={key: max(0, grade - 1) for key in slots if key != slot},
                           weapon_levels={key: min(index + 1, 5) for key in slots},
                           armor_levels={key: min(index + 1, 2) for key in slots},
                           weapon_classes={key: index + 1 for key in slots},
                           slot_items={key: sorted(ids)[(index - 1) % len(ids)] for key, ids in item_candidates.items() if index},
                           enabled_skills={key: skills for key in skill_ids},
                           used_skills=[key for key in skill_ids if index >= 2 and key % 2 == index % 2],
                           pure_jobs=jobs, variables=variables))
    return result


def run(core, parser, runtime, body, profile):
    ctx = core.CalculationContext(
        variables=dict(profile["variables"]),
        slot_grades=dict(profile["slot_grades"]), weapon_level_map=dict(profile["weapon_levels"]),
        armor_level_map=dict(profile["armor_levels"]), weapon_type_map=dict(profile["weapon_classes"]),
        slot_item_id_map=dict(profile["slot_items"]), enabled_skill_levels=dict(profile["enabled_skills"]),
        used_skill_levels=dict.fromkeys(profile["used_skills"], True), pure_jobs=list(profile["pure_jobs"]),
    )
    return parser(body, profile["refine"], profile["get_values"], profile["grade"],
                  runtime.data.unit_map, runtime.data.size_map, runtime.data.effect_map,
                  current_location_slot=profile["current_slot"], context=ctx,
                  dependencies=core.fork_core_dependencies(runtime.core.dependencies))


def export_evaluation(core, runtime, raw_blocks, out):
    scripts = {}
    for item, block in sorted(raw_blocks.items()):
        offset, body = script_body(block)
        if any(line.split("--", 1)[0].strip() for line in body.splitlines()):
            scripts[item] = offset, body
    if len(scripts) != 14274:
        raise ValueError(f"frozen nonempty script census changed: {len(scripts)}")
    profiles = profiles_for(scripts)
    trace = Trace()
    parser = instrument(core, trace)
    # Prove instrumentation leaves actual output unchanged on deterministic
    # representatives before exporting the complete census.
    for _, (offset, body) in list(scripts.items())[::1000]:
        trace.reset(offset)
        assert run(core, parser, runtime, body, profiles[2]) == run(
            core, core.parse_lua_effects_with_variables, runtime, body, profiles[2])
    (out / "evaluation_profiles.json").write_text(json.dumps(profiles), encoding="utf-8")
    count = 0
    targeted = 0
    base_covered = 0
    all_calls = 0
    search_rows = []
    # Start with high-coverage profiles, while interleaving all four bases.
    search_bases = [profiles[index] for index in (2, 3, 1, 0)]
    with (out / "evaluation_trace.jsonl").open("w", encoding="utf-8", newline="\n") as stream:
        for item, (offset, body) in scripts.items():
            callsites = {offset + index for index, line in enumerate(source_lines(body), 1)
                         if CALL.fullmatch(line)}
            covered = set()
            for profile in profiles:
                trace.reset(offset)
                run(core, parser, runtime, body, profile)
                steps = trace.export()
                covered.update(step["line"] for step in steps if step["kind"] == "call")
                row = {"item": item, "profile": profile["name"], "steps": steps}
                stream.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")
                count += 1
            if not covered <= callsites:
                raise ValueError(f"callsite extraction disagreement: {item} {covered - callsites}")
            all_calls += len(callsites)
            base_covered += len(covered)
            if covered == callsites:
                continue
            expressions = dependency_expressions(body)
            attempted = 0
            initial_missing = len(callsites - covered)
            total_domain = domain_size(expressions, search_bases)
            termination = "domain_exhausted"
            for base, patch in candidates(expressions, search_bases):
                if attempted >= MAX_PER_SCRIPT:
                    termination = "per_script_limit"
                    break
                if targeted >= MAX_TOTAL:
                    termination = "global_limit"
                    break
                attempted += 1
                targeted += 1
                profile = mutate(base, patch)
                trace.reset(offset)
                run(core, parser, runtime, body, profile)
                steps = trace.export()
                covered.update(step["line"] for step in steps if step["kind"] == "call")
                row = {"item": item, "profile": f"target-{targeted}", "base_profile": base["name"],
                       "patch": patch, "steps": steps}
                stream.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")
                if covered == callsites:
                    termination = "covered"
                    break
            search_rows.append(dict(item=item, attempted=attempted, candidate_space=str(total_domain),
                                    initial_missing=initial_missing, remaining=sorted(callsites - covered),
                                    termination=termination, expressions=expressions))
    if all_calls != 72048 or base_covered != 67865:
        raise ValueError(f"frozen base callsite census changed: {all_calls} / {base_covered}")
    search_summary = dict(
        base_contexts=count, targeted_contexts=targeted, all_calls=all_calls, base_covered=base_covered,
        remaining=sum(len(row["remaining"]) for row in search_rows),
        max_per_script=MAX_PER_SCRIPT, max_total=MAX_TOTAL,
        terminations={reason: sum(row["termination"] == reason for row in search_rows)
                      for reason in ("covered", "domain_exhausted", "per_script_limit", "global_limit")},
    )
    (out / "evaluation_search.json").write_text(
        json.dumps({"summary": search_summary, "scripts": search_rows}, ensure_ascii=False),
        encoding="utf-8")
    print(f"Exported {count} frozen execution traces ({len(scripts)} scripts x {len(profiles)} contexts)")
    print(f"Targeted search: {json.dumps(search_summary)}")



if __name__ == "__main__":
    import sys

    root = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(root))
    import ro_core as core

    runtime = core.build_production_core_runtime(root / "data")
    raw_blocks = {}
    for name in ("EquipmentProperties.lua", "USER_EquipmentProperties.lua"):
        raw_blocks.update(core.parse_equipment_blocks(
            (root / "data" / name).read_text(encoding="utf-8-sig"), verbose=False))
    out = Path(__file__).resolve().parent / "target" / "reference"
    out.mkdir(parents=True, exist_ok=True)
    export_evaluation(core, runtime, raw_blocks, out)
