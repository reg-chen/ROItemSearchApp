"""Finite, source-directed context enumeration for unvisited effect call sites."""
import itertools
import math
import re
from collections import defaultdict

QUERY = re.compile(
    r"\b(get|GetRefineLevel|GetEquipGradeLevel|GetEquipArmorLv|GetEquipWeaponLv|"
    r"GetWeaponClass|GetSkillLevel|GUSklv|GetItemIDLocation|GetPetRelationship|"
    r"IsPremiumPcCafe|CheckJobGroup2|GetPureJob)\s*\(\s*(GetLocation\s*\(\s*\)|\d*)\s*\)"
)
CONDITION = re.compile(r"^(?:if|elseif|elif)\s+(.*?)\s+then\s*$")
ASSIGN = re.compile(r"^(?:local\s+)?([A-Za-z_]\w*)\s*=\s*(.*)$")
IDENTIFIER = re.compile(r"\b[A-Za-z_]\w*\b")
INTEGER = re.compile(r"(?<![\w.])-?\d+(?![\w.])")
# Hard limits apply to attempted distinct contexts, not merely successful ones.
MAX_PER_SCRIPT = 512
MAX_TOTAL = 150_000

# Refine/grade/gear types are finite domains. Variable inputs additionally use
# a threshold-neighbour partition of the source literals and a small stat grid.
STAT_GRID = (0, 1, 10, 20, 40, 60, 80, 90, 100, 110, 120, 125, 130, 150, 175, 200, 250, 275)


def source_lines(body):
    return [raw.split("--", 1)[0].strip() for raw in body.splitlines()]


def dependency_expressions(body):
    lines = source_lines(body)
    conditions = [m[1] for line in lines if (m := CONDITION.fullmatch(line))]
    assignments = defaultdict(list)
    for line in lines:
        if match := ASSIGN.fullmatch(line):
            assignments[match[1]].append(match[2])
    expressions = list(conditions)
    expanded = set()
    cursor = 0
    while cursor < len(expressions):
        expr = expressions[cursor]
        cursor += 1
        for name in IDENTIFIER.findall(expr):
            if name not in expanded and name in assignments:
                expanded.add(name)
                expressions.extend(assignments[name])
        if "GetEquipTempValue" in expr and "temporary" not in expanded:
            expanded.add("temporary")
            expressions.extend(line for line in lines if line.startswith("SetEquipTempValue("))
        if "GetSkillLevel" in expr and "grant" not in expanded:
            expanded.add("grant")
            expressions.extend(line for line in lines if line.startswith("EnableSkill("))
    return expressions


def neighbours(numbers, low=0, high=1000):
    return {n + delta for n in numbers for delta in (-1, 0, 1) if low <= n + delta <= high}


def dimensions(expressions, base):
    result = defaultdict(set)
    stat_keys = set(base["variables"])
    slot = base["current_slot"]
    for expr in expressions:
        # Exclude identifier/query arguments from numeric threshold collection.
        stripped = QUERY.sub(" ", expr)
        literals = {int(n) for n in INTEGER.findall(stripped)}
        stat_values = set(STAT_GRID) | neighbours(literals)
        for name in IDENTIFIER.findall(stripped):
            if name in stat_keys:
                result["variables", name].update(stat_values)
        for match in QUERY.finditer(expr):
            query, arg = match.groups()
            current = arg.startswith("GetLocation")
            key = slot if current else int(arg) if arg else 0
            if query == "get":
                result["get_values", key].update(stat_values)
            elif query == "GetRefineLevel":
                result["refine", key].update(range(21))
            elif query == "GetEquipGradeLevel":
                result["grade" if current else "slot_grades", key].update(range(5))
            elif query == "GetPetRelationship":
                result["grade", slot].update(range(5))
            elif query == "GetEquipArmorLv":
                result["armor_levels", key].update(range(3))
            elif query == "GetEquipWeaponLv":
                result["weapon_levels", key].update(range(6))
            elif query == "GetWeaponClass":
                result["weapon_classes", key].update(set(range(25)) | neighbours(literals, 0, 100))
            elif query == "GetSkillLevel":
                result["enabled_skills", key].update(set(range(11)) | neighbours(literals, 0, 20))
            elif query == "GUSklv":
                result["used_skills", key].update((0, 1))
            elif query == "GetItemIDLocation":
                # Official IDs are categorical, not dense numeric intervals.
                adjacent = re.match(r"\s*(?:==|~=|!=)\s*(\d+)", expr[match.end():])
                result["slot_items", key].update((0, 1))
                if adjacent:
                    result["slot_items", key].add(int(adjacent[1]))
                else:
                    result["slot_items", key].update(n for n in literals if 0 <= n <= 2**64 - 1)
            elif query == "GetPureJob":
                adjacent = re.match(r"\s*(?:==|~=|!=)\s*(\d+)", expr[match.end():])
                if adjacent:
                    result["pure_jobs", int(adjacent[1])].update((0, 1))
            elif query == "IsPremiumPcCafe":
                result["variables", "premium_pc_cafe"].update((0, 1, 2))
            elif query == "CheckJobGroup2":
                result["variables", "job_group2"].update(set(range(30)) | neighbours(literals, 0, 100))
    return result


def base_value(base, field, key):
    if field in ("pure_jobs", "used_skills"):
        return int(key in base[field])
    # An absent override and an explicit equal grade are distinct when another
    # coordinate mutates the regular grade of the same slot.
    if field == "slot_grades":
        return base[field].get(key)
    return base[field].get(key, None if field == "variables" and key == "job_group2" else 0)


def mutate(base, patch):
    profile = dict(base)
    for field, key, value in patch:
        if field in ("pure_jobs", "used_skills"):
            members = set(profile[field])
            if value:
                members.add(key)
            else:
                members.discard(key)
            profile[field] = sorted(members)
        else:
            profile[field] = dict(profile[field])  # copy, preserving integer keys
            profile[field][key] = value
    return profile


def candidates(expressions, profiles):
    """Enumerate finite products in increasing mutation count, interleaving bases.

    Each base is included in the original census. Every emitted patch actually
    changes at least one coordinate. Stop externally on coverage or a hard limit.
    """
    plans = []
    for base in profiles:
        domains = dimensions(expressions, base)
        axes = []
        for (field, key), values in sorted(domains.items()):
            original = base_value(base, field, key)
            # Closest values first; tie-break by numeric value, deterministic.
            alternatives = sorted(values - {original}, key=lambda value: (abs(value - (original or 0)), value))
            if alternatives:
                axes.append([(field, key, value) for value in alternatives])
        axes.sort(key=len)  # categorical coordinates before wide numeric grids
        plans.append((base, axes))
    for width in range(1, max((len(axes) for _, axes in plans), default=0) + 1):
        generators = [
            (base, (delta for selected in itertools.combinations(axes, width)
                    for delta in itertools.product(*selected)))
            for base, axes in plans if len(axes) >= width
        ]
        while generators:
            remaining = []
            for base, generator in generators:
                patch = next(generator, None)
                if patch is not None:
                    yield base, patch
                    remaining.append((base, generator))
            generators = remaining


def domain_size(expressions, profiles):
    return sum(math.prod(
        len(values - {base_value(base, field, key)}) + 1
        for (field, key), values in dimensions(expressions, base).items()
    ) - 1 for base in profiles)
