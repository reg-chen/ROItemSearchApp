"""Sanitize real legacy builds and export their frozen Python calculation oracle.

Preparation reads a private ZIP in memory, never extracts names/paths, and writes
only reviewed gameplay fields. A sample is admitted only if the frozen numeric
projection (or exact slot-validation rejection) is unchanged. CI consumes only
the sanitized directory; it never needs the source archive.
"""
import argparse
import ast
from collections import Counter
from contextlib import redirect_stdout, redirect_stderr
import csv
import hashlib
import io
import json
import math
from pathlib import Path
import re
import sys
import zipfile

HERE = Path(__file__).resolve().parent
BASELINE = "699d06cb35eac5f1b1651f56493b8877d01a3273"
FIXTURES = HERE / "fixtures" / "real_builds"
# Frozen ItemSearchApp.py stat_fields / refine_parts, including projectile slot.
STAT_FIELDS = {
    11: "BaseLv", 12: "JobLv", 19: "JOB", 200: "MHP", 202: "MSP",
    32: "STR", 33: "AGI", 34: "VIT", 35: "INT", 36: "DEX", 37: "LUK",
    255: "POW", 256: "STA", 257: "WIS", 258: "SPL", 259: "CON", 260: "CRT",
    263: "石碑開啟格數", 264: "石碑精煉",
}
PARTS = {
    "頭上": 10, "頭中": 11, "頭下": 12, "鎧甲": 2, "右手(武器)": 4,
    "投擲物品": 110, "左手(盾牌)": 3, "披肩": 5, "鞋子": 6, "飾品右": 7,
    "飾品左": 8, "影子鎧甲": 30, "影子手套": 31, "影子盾牌": 32,
    "影子鞋子": 33, "影子耳環右": 34, "影子墬子左": 35, "服飾頭上": 41,
    "服飾頭中": 42, "服飾頭下": 43, "服飾斗篷": 44, "符文石碑": 100,
    "寵物蛋": 101, "技能": 102,
}
REFINE_PARTS = {
    part: {"slot": slot, "type": (
        "裝備" if slot < 30 or slot == 110 else "影子" if slot < 40
        else "服飾" if slot < 50 else {100: "石碑", 101: "寵物", 102: "技能"}[slot]
    )} for part, slot in PARTS.items()
}
PET_GRADES = {
    "非常陌生": 0, "稍微陌生": 1, "普通": 2, "稍微親密": 3, "非常親密": 4,
}
GRADE_INDEX_MAPS = {"寵物蛋": PET_GRADES}
NUMERIC_FIELDS = (set(STAT_FIELDS.values()) - {"JOB"}) | set(PARTS) | {
    "size", "element", "race", "class", "def", "defc", "res", "mdef",
    "mdefc", "mres", "element_lv", "monster_luk",
}
ITEM_FIELDS = {f"{part}_{suffix}" for part in PARTS
               for suffix in ("equip", "card1", "card2", "card3", "card4")}
NOTE_FIELDS = {f"{part}_note" for part in PARTS}
GRADE_FIELDS = {f"{part}_階級" for part in PARTS}
META = "_roitemsearch_build"
COMBAT = "_roitemsearch_combat"
FIELDS = NUMERIC_FIELDS | ITEM_FIELDS | NOTE_FIELDS | GRADE_FIELDS | {
    "JOB", "skill_name", "buff", META, COMBAT,
}
NUMBER = re.compile(r"[+-]?\d+(?:\.\d+)?")
CALL = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)\((-?\d+(?:\s*,\s*-?\d+)*)\)")
COMBAT_NUMBERS = {
    "skill_id", "skill_level", "attack_element", "hp_percent", "sp_percent",
    "damage_multiplier_percent", "betelgeuse_def", "betelgeuse_soul",
    "betelgeuse_reduction_percent", "monster_attack_element",
}
SPECIAL_FLAGS = {
    "wanzih", "poison_weak", "magic_poison", "attribute_seal", "sneak_attack",
    "spore_attack", "dark_crow", "rush_attack", "oleum_attack", "lex_aeterna",
}
MONSTER_NUMBERS = {
    "monster_f_atk", "monster_c_atk", "monster_f_matk", "monster_c_matk",
    "monster_LUK", "class_id", "def_after", "def_before", "element_id",
    "element_lv", "level", "mdef_after", "mdef_before", "monster_id", "mres",
    "race_id", "res", "size_id",
}
FORMULA_COLUMNS = {
    "Calculation", "Special_Calculation", "combo", "combo_Special_Calculation",
    "skill_SpecialATK", "Critical_hit", "Special_Critical_hit",
}


class Reject(ValueError):
    """Reason codes only; never put private source data into errors."""


def require(condition, reason):
    if not condition:
        raise Reject(reason)


def is_number(value, *, blank=False):
    if type(value) is int:
        return abs(value) < 10**16
    if type(value) is float:
        return math.isfinite(value) and abs(value) < 10**16
    return isinstance(value, str) and (
        (blank and not value.strip()) or (
            len(value) <= 32 and NUMBER.fullmatch(value.strip()) is not None
            and abs(float(value)) < 10**16
        )
    )


def object_no_duplicates(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate_json_key")
        result[key] = value
    return result


def load_build(data):
    return json.loads(data, object_pairs_hook=object_no_duplicates)


class Oracle:
    def __init__(self, frozen):
        sys.path.insert(0, str(frozen))
        import ro_core as core
        self.core = core
        self.runtime = core.build_production_core_runtime(frozen / "data")
        self.names = Counter(row["name"] for row in self.runtime.data.parsed_items.values())
        self.skills = set(self.runtime.data.skill_map.values())
        self.opcodes = {row["name"]: len(row["args"])
                        for row in core.stage21_9_note_function_catalog()["functions"]}
        # The frozen equipment parser supports this opcode even though the
        # note-editor catalog does not expose it.
        self.opcodes["AddEXPPercent_KillRace"] = 2
        with (frozen / "data" / "skillneme.csv").open(encoding="utf-8-sig", newline="") as file:
            self.formula_names = {
                token for row in csv.DictReader(file) for key in FORMULA_COLUMNS
                for token in re.findall(r"[A-Za-z_][A-Za-z0-9_]*", row.get(key) or "")
            } | {"floor", "ceil", "trunc"}

    def formula(self, value):
        require(isinstance(value, str) and value.isascii() and len(value) <= 4096,
                "unreviewed_formula")
        if not value.strip() or value.strip() == "None":
            return
        try:
            nodes = list(ast.walk(ast.parse(value.strip(), mode="eval")))
        except SyntaxError as exc:
            raise Reject("unreviewed_formula") from exc
        allowed = (ast.Expression, ast.BinOp, ast.UnaryOp, ast.Add, ast.Sub,
                   ast.Mult, ast.Div, ast.FloorDiv, ast.Mod, ast.Pow, ast.UAdd,
                   ast.USub, ast.Constant, ast.Name, ast.Call, ast.Load)
        require(len(nodes) <= 256, "unreviewed_formula")
        for node in nodes:
            require(isinstance(node, allowed), "unreviewed_formula")
            if isinstance(node, ast.Name):
                require(node.id in self.formula_names, "unreviewed_formula")
            elif isinstance(node, ast.Constant):
                require(type(node.value) in (int, float) and is_number(node.value),
                        "unreviewed_formula")
            elif isinstance(node, ast.Call):
                require(isinstance(node.func, ast.Name) and not node.keywords, "unreviewed_formula")
                if node.func.id in {"GSklv", "GUSklv"}:
                    # Frozen _stage17_replace_calls resolves these skill queries
                    # before evaluating the arithmetic expression.
                    require(len(node.args) == 1 and isinstance(node.args[0], ast.Constant)
                            and type(node.args[0].value) is int
                            and 0 < node.args[0].value < 2**32, "unreviewed_formula")
                else:
                    require(node.func.id in {"floor", "ceil", "trunc"}, "unreviewed_formula")

    def combat(self, value, redactions):
        require(isinstance(value, dict) and set(value) <= COMBAT_NUMBERS | {
            "formula_override", "use_logout_hpsp", "special", "monster", "skill_weights",
        }, "unreviewed_combat_fields")
        result = {}
        for key, entry in value.items():
            if key in COMBAT_NUMBERS:
                require((key == "skill_id" and entry is None) or is_number(entry),
                        "non_numeric_combat")
            elif key == "formula_override":
                self.formula(entry)
            elif key == "use_logout_hpsp":
                require(type(entry) is bool, "non_boolean_combat")
            elif key == "special":
                require(isinstance(entry, dict) and set(entry) <= SPECIAL_FLAGS | {"total_srl"},
                        "unreviewed_special_fields")
                require(all(type(v) is bool if k in SPECIAL_FLAGS else is_number(v)
                            for k, v in entry.items()), "invalid_special_value")
            elif key == "skill_weights":
                require(isinstance(entry, dict) and set(entry) <= {"weapon", "shield", "cart"}
                        and all(is_number(v) for v in entry.values()), "unreviewed_skill_weights")
            elif key == "monster":
                require(isinstance(entry, dict) and set(entry) <= MONSTER_NUMBERS | {"name"},
                        "unreviewed_monster_fields")
                require(all(is_number(v, blank=True) for k, v in entry.items() if k != "name"),
                        "non_numeric_monster")
                redactions["monster_name_fields"] += "name" in entry
                entry = {k: v for k, v in entry.items() if k != "name"}
            result[key] = entry
        return result

    def sanitize(self, build):
        require(isinstance(build, dict) and set(build) <= FIELDS, "unreviewed_build_fields")
        result = {}
        redactions = Counter()
        for key, value in build.items():
            if key in NUMERIC_FIELDS:
                require(is_number(value, blank=True), "non_numeric_build_value")
            elif key in ITEM_FIELDS:
                require(isinstance(value, str) and (not value or value in self.names),
                        "unresolved_item_name")
            elif key in GRADE_FIELDS:
                require(isinstance(value, str) and (
                    value in {"N", "D", "C", "B", "A"} or value.isascii() and value.isdigit()
                    and len(value) <= 2 and int(value) <= 20
                    or key == "寵物蛋_階級" and value in PET_GRADES
                ), "unreviewed_grade")
            elif key == "JOB":
                require(isinstance(value, str) and (
                    not value or bool(self.core._character_build_resolve_job_id(
                        value, self.runtime.data.job_dict))
                ), "unresolved_job")
            elif key == "skill_name":
                require(isinstance(value, str) and (not value or value in self.skills
                        or value.isascii() and value.isdigit()
                        and int(value) in self.runtime.data.skill_map), "unresolved_skill")
            elif key == "buff":
                require(isinstance(value, str) and (
                    not value.strip() or re.fullmatch(r"\s*\d+(?:[,\s]+\d+)*\s*", value)
                ), "unreviewed_buff")
            elif key in NOTE_FIELDS:
                require(isinstance(value, str), "unreviewed_note")
                lines = []
                for raw in value.splitlines():
                    line = raw.strip()
                    if not line:
                        continue
                    match = CALL.fullmatch(line)
                    if match:
                        args = match[2].split(",")
                        require(self.opcodes.get(match[1]) == len(args)
                                and all(is_number(int(arg)) for arg in args), "unreviewed_note_call")
                        lines.append(line)
                    else:
                        # Human text may contain identifying information. Reject
                        # syntax-like/ASCII text rather than silently dropping
                        # an unreviewed instruction; parity is checked below.
                        require(not line.isascii() and not re.search(r"[A-Za-z_]\w*\s*\(", line),
                                "unreviewed_note")
                        redactions["note_text_lines"] += 1
                value = "\n".join(lines)
            elif key == META:
                require(isinstance(value, dict) and set(value) == {"schema", "version"}
                        and value["schema"] == self.core.CHARACTER_BUILD_SCHEMA
                        and type(value["version"]) is int and 0 <= value["version"] <= 2,
                        "unreviewed_schema")
            elif key == COMBAT:
                value = self.combat(value, redactions)
            result[key] = value
        return result, redactions

    def snapshot(self, build):
        # Never expose raw parser diagnostics or source filenames during ingest.
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            try:
                result = self.core.calculate_character_build(
                    build, runtime=self.runtime, stat_fields=STAT_FIELDS,
                    refine_parts=REFINE_PARTS, grade_index_maps=GRADE_INDEX_MAPS,
                )
            except ValueError as exc:
                if str(exc).startswith("裝備部位不符："):
                    return {"outcome": "slot_rejected", "reason": str(exc)}
                raise Reject("unreviewed_calculation_error") from exc
        damage = result.damage_result.to_dict() if result.damage_result else None
        return {
            "outcome": "calculated" if damage is not None else "no_damage",
            "stats": result.stat_summary,
            "status": result.status,
            "armor_bonus": result.armor_bonus,
            "numeric_effects": [
                [name, unit, [value for value, _ in entries]]
                for (name, unit), entries in result.effect_result.legacy_effect_dict.items()
            ],
            "active_combos": result.effect_result.triggered_combo_ids,
            "damage": damage,
        }


def prepare(oracle, archive, output):
    require(not output.exists() or not any(output.iterdir()), "output_not_empty")
    accepted, excluded, removed = [], Counter(), Counter()
    with zipfile.ZipFile(archive) as source:
        entries = [entry for entry in source.infolist() if not entry.is_dir()]
        require(len(entries) <= 1000 and sum(e.file_size for e in entries) <= 64 * 1024**2,
                "archive_limit")
        for entry in entries:
            try:
                require(entry.filename.lower().endswith(".json") and entry.file_size <= 2 * 1024**2,
                        "unsupported_archive_entry")
                build = load_build(source.read(entry).decode("utf-8-sig"))
                clean, redactions = oracle.sanitize(build)
                old, new = oracle.snapshot(build), oracle.snapshot(clean)
                require(old == new, "calculation_changed_by_redaction")
                encoded = json.dumps(clean, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
                accepted.append((hashlib.sha256(encoded.encode()).hexdigest(), clean, new["outcome"]))
                removed.update(redactions)
            except Reject as exc:
                excluded[str(exc)] += 1
            except Exception:
                # Unexpected input/calculation failures are quarantined by count
                # rather than emitting a traceback containing raw source data.
                excluded["unreviewed_input"] += 1
    require(bool(accepted), "no_approved_samples")
    output.mkdir(parents=True, exist_ok=True)
    cases = []
    # Order depends only on sanitized game data, never on the source filenames
    # or ZIP entry ordering. No original filename/hash/archive metadata saved.
    for index, (_, clean, outcome) in enumerate(sorted(accepted, key=lambda entry: entry[0]), 1):
        name = f"case-{index:03}.json"
        (output / name).write_text(json.dumps(clean, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        cases.append({"file": name, "outcome": outcome})
    manifest = {
        "schema": "ro-real-legacy-builds-v1", "baseline": BASELINE,
        "received": len(entries), "retained": len(cases), "excluded": dict(excluded),
        "redactions_in_retained_builds": dict(removed), "cases": cases,
    }
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print("Retained", len(cases), "of", len(entries), "outcomes",
          dict(Counter(case["outcome"] for case in cases)), "excluded", dict(excluded))


def verify(oracle, fixtures, output):
    manifest = load_build((fixtures / "manifest.json").read_text(encoding="utf-8"))
    require(manifest["baseline"] == BASELINE and manifest["schema"] == "ro-real-legacy-builds-v1",
            "fixture_manifest_version")
    expected_files = {case["file"] for case in manifest["cases"]}
    require(len(expected_files) == manifest["retained"] == len(manifest["cases"])
            and set(path.name for path in fixtures.glob("case-*.json")) == expected_files
            and manifest["received"] == manifest["retained"] + sum(manifest["excluded"].values()),
            "fixture_manifest_count")
    from attack_reference import capture
    from damage_reference import capture as capture_damage
    results = []
    for case in manifest["cases"]:
        name = case["file"]
        require(re.fullmatch(r"case-\d{3}\.json", name), "fixture_filename")
        build = load_build((fixtures / name).read_text(encoding="utf-8"))
        clean, redactions = oracle.sanitize(build)
        require(clean == build and not any(redactions.values()), "fixture_not_sanitized")
        with capture(oracle.core) as attack_stages, capture_damage(oracle.core) as damage_stages:
            snapshot = oracle.snapshot(build)
        require(snapshot["outcome"] == case["outcome"], "fixture_outcome_changed")
        require(len(attack_stages) == int(snapshot["outcome"] == "calculated"), "attack_stage_count")
        if attack_stages:
            snapshot["attack_base_projection"] = attack_stages[0]
            require(len(damage_stages) == len(snapshot["damage"]["raw_segments"]), "damage_segment_count")
            snapshot["damage_segment_projection"] = damage_stages
        else:
            require(not damage_stages, "unexpected_damage_segments")
        results.append({"case": name, **snapshot})
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps({
        "baseline": BASELINE, "cases": results,
    }, ensure_ascii=False, allow_nan=False, separators=(",", ":")), encoding="utf-8")
    print("Verified", len(results), "sanitized real builds:",
          dict(Counter(case["outcome"] for case in results)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frozen", type=Path)
    parser.add_argument("--prepare", type=Path, help="Private ZIP; not used in CI")
    parser.add_argument("--fixtures", type=Path, default=FIXTURES)
    parser.add_argument("--output", type=Path, default=HERE / "target" / "reference" / "real-builds.json")
    args = parser.parse_args()
    oracle = Oracle(args.frozen.resolve())
    if args.prepare:
        prepare(oracle, args.prepare, args.fixtures)
    else:
        verify(oracle, args.fixtures, args.output)


if __name__ == "__main__":
    main()
