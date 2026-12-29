"""Migration-only generator: never executes Lua, never rewrites the frozen input.
Existing v0 Python compatibility sources remain as comparison evidence until
the new Rust catalog wiring is completed. Use --check for deterministic checks.
"""
import argparse
import ast
import csv
import hashlib
import json
from pathlib import Path
import re
import uuid
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = HERE / "data" / "json"
BASELINE = "699d06cb35eac5f1b1651f56493b8877d01a3273"
STR = r'"(?:\\.|[^"\\])*"'
NUM = r'(?:nil|\d+(?:\.\d+)?)'


def read_text(path):
    return path.read_text(encoding="utf-8-sig")


def frozen_functions(source, filename, names, namespace):
    tree = ast.parse(read_text(source / filename))
    nodes = [n for n in tree.body if isinstance(n, (ast.ClassDef, ast.FunctionDef)) and n.name in names]
    if {n.name for n in nodes} != names:
        raise ValueError(f"Missing frozen reference functions in {filename}")
    exec(compile(ast.Module(body=nodes, type_ignores=[]), filename, "exec"), namespace)
    return namespace


def list_table(value):
    if not isinstance(value, dict) or list(value) != list(range(1, len(value) + 1)):
        raise ValueError("expected ordered Lua array")
    return list(value.values())


def frozen_dict(source, filename, name):
    tree = ast.parse(read_text(source / filename))
    matches = [n for n in tree.body if isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id == name for t in n.targets)]
    if len(matches) != 1:
        raise ValueError(f"missing/duplicate {name} in {filename}")
    # Reject duplicate literal keys rather than silently taking the last one.
    value = matches[0].value
    if not isinstance(value, ast.Dict):
        raise ValueError("expected literal dictionary")
    keys = [ast.literal_eval(k) for k in value.keys]
    if len(set(keys)) != len(keys):
        raise ValueError(f"duplicate literal key in {name}")
    return ast.literal_eval(value)


# Deterministic initial allocation only. Once migrated, retain each explicit
# custom ID on edits or rename, rather than generating new IDs at runtime.
NAMESPACE = uuid.UUID("5f04ba49-98d3-53b7-956e-78cf9247c168")


def custom_id(kind, identity):
    return "custom:" + uuid.uuid5(NAMESPACE, f"{kind}:{identity}").hex


def rule_code(kind, record):
    # Identity allocated once, stored as data. A reorder of distinct rows
    # does not renumber them. Formula/description edits retain the explicit
    # generated ID after the original migration snapshot is accepted.
    identity = dumps(record)
    return custom_id(kind, identity)


def parse_skill(source):
    namespace = frozen_functions(source, "rune_data.py", {"read_rune_tables"}, {"json": json, "re": re})
    definitions = {}
    namespace["read_rune_tables"](read_text(source / "data/USER_SkillTriggers.lua"), definitions)
    if set(definitions) != {"Bindings", "Triggers"}:
        raise ValueError("unexpected skill trigger tables")
    # Preserve code evidence; numeric IDs are canonical for the new rules.
    codes = {}
    with (source / "data/skillneme.csv").open(encoding="utf-8-sig", newline="") as fp:
        for row in csv.DictReader(fp):
            code, raw = row["Code"].strip(), row["ID"].strip()
            if code and raw.isdecimal() and int(raw) > 0:
                identifier = int(raw)
                if code in codes and codes[code] != identifier:
                    raise ValueError(f"ambiguous official skill code: {code}")
                codes[code] = identifier

    def skill_ids(values):
        return [codes["BA_FROSTJOKE" if code == "BA_FROSTJOKER" else code] for code in values]

    bindings = [
        {"buff_entry_id": custom_id("buff", label), "legacy_label": label, "skill_ids": skill_ids(list_table(values)), "source_skill_codes": list_table(values)}
        for label, values in definitions["Bindings"].items()
    ]
    mapping = {
        "Item": "item_id", "Seconds": "seconds", "Description": "description", "FollowUp": "follow_up",
        "Chance": "chance_pct", "Grade": "minimum_grade", "Refine": "minimum_refine", "Sum": "minimum_combined_refine",
        "Partners": "partner_item_ids", "Requires": "required_item_ids", "Jobs": "job_ids", "PureJob": "pure_job_id",
        "WeaponTypes": "weapon_type_ids", "Learned": "learned_skill_requirements", "Effects": "effect_lines",
    }
    arrays = {"Partners", "Requires", "Jobs", "WeaponTypes", "Learned", "Effects"}
    rules = []
    for rule in list_table(definitions["Triggers"]):
        if not set(rule) <= set(mapping) | {"Skills"}:
            raise ValueError(f"unknown skill fields: {set(rule) - set(mapping) - {'Skills'}}")
        row = {}
        for key, value in rule.items():
            if key == "Skills":
                row["source_skill_codes"] = list_table(value)
                row["skill_ids"] = skill_ids(row["source_skill_codes"])
            elif key == "Learned":
                row[mapping[key]] = [list_table(v) for v in list_table(value)]
            elif key in arrays:
                row[mapping[key]] = list_table(value)
            else:
                row[mapping[key]] = value
        row["rule_code"] = rule_code("skill-trigger", row)
        rules.append(row)
    assert len(rules) == 83 and len({r["rule_code"] for r in rules}) == 83
    return {"schema_version": 1, "bindings": bindings, "rules": rules}


class Cursor:
    def __init__(self, text):
        self.text = text
        self.pos = 0

    def skip(self):
        while True:
            match = re.match(r"\s+|--[^\n]*", self.text[self.pos:])
            if not match:
                return
            self.pos += match.end()

    def match(self, pattern):
        self.skip()
        matched = re.match(pattern, self.text[self.pos:])
        if matched:
            self.pos += matched.end()
        return matched

    def expect(self, pattern):
        match = self.match(pattern)
        if not match:
            raise ValueError(f"unexpected source at line {self.text[:self.pos].count(chr(10)) + 1}: {pattern}")
        return match

    def done(self):
        self.skip()
        if self.pos != len(self.text):
            raise ValueError("unparsed trailing data")


def parse_attack(source):
    raw = read_text(source / "data/USER_AttackTriggers.lua")
    previous = frozen_functions(source, "ro_core.py", {"TriggerRows", "parse_trigger_groups", "described_trigger_groups", "_trigger_formula_line", "read_attack_triggers"}, {"json": json, "re": re, "ast": ast})
    frozen = previous["read_attack_triggers"](raw)
    c = Cursor(raw)
    c.expect(r"UserAttackTriggers\s*=\s*\{")
    items = []
    seen = set()
    while not c.match(r"\}"):
        item = c.expect(rf'\[(\d+)\]\s*=\s*\{{\s*Name\s*=\s*({STR})\s*,\s*Kind\s*=\s*({STR})\s*,')
        item_id = int(item[1])
        if item_id in seen or item_id == 0:
            raise ValueError("duplicate/zero trigger item")
        seen.add(item_id)
        rows = []
        while not c.match(r"\}\s*,"):
            row = c.expect(rf'\{{\s*Attack\s*=\s*({STR})\s*,\s*Transform\s*=\s*({STR})\s*,\s*ChancePct\s*=\s*({NUM})\s*,\s*Seconds\s*=\s*({NUM})\s*,')
            desc = json.loads(c.expect(rf'Source\s*=\s*({STR})\s*,')[1])
            requires = c.match(rf'Requires\s*=\s*({STR})\s*,')
            if requires:
                requirements = [list(group) for group in previous["parse_trigger_groups"](json.loads(requires[1]))]
                provenance = "explicit"
            else:
                # The frozen parser can derive a name-based condition when
                # Requires is absent. Never silently assume such a rule is
                # unconditional; the current full corpus has no such row.
                if previous["described_trigger_groups"](desc):
                    raise ValueError(f"unresolved inferred attack condition on item {item_id}")
                requirements = []
                provenance = "none"
            c.expect(r"OnTrigger\s*=\s*function\(\s*\)")
            ending = re.search(r"(?m)^\s*end\s*\}\s*,", c.text[c.pos:])
            if not ending:
                raise ValueError("unclosed attack effect")
            body = c.text[c.pos:c.pos + ending.start()]
            c.pos += ending.end()
            lines = [line.strip() for line in body.splitlines() if line.strip()]
            old_desc, old_effect = frozen[item_id][len(rows)]
            if desc != old_desc or "\n".join(lines) != old_effect:
                raise ValueError(f"frozen attack semantics differ for {item_id} rule {len(rows) + 1}")
            if (item_id, len(rows)) in frozen.requirements:
                assert requirements == [list(group) for group in frozen.requirements[item_id, len(rows)]]
            else:
                assert not requirements
            result = {"attack_label": json.loads(row[1]), "transform_label": json.loads(row[2]),
                      "chance_pct": None if row[3] == "nil" else json.loads(row[3]),
                      "seconds": None if row[4] == "nil" else json.loads(row[4]),
                      "description": desc, "requirement_source": provenance, "requires_any_of": requirements,
                      "effect_lines": lines}
            result["rule_code"] = rule_code("attack-trigger", {"item_id": item_id, **result})
            rows.append(result)
        assert len({r["rule_code"] for r in rows}) == len(rows)
        assert len(rows) == len(frozen[item_id])
        items.append({"item_id": item_id, "label": json.loads(item[2]), "kind": json.loads(item[3]), "rules": rows})
    c.done()
    assert seen == set(frozen) and len(items) == 304 and sum(len(item["rules"]) for item in items) == 346
    return {"schema_version": 1, "items": items}


def parse_equipment(source):
    text = read_text(source / "data/USER_EquipmentProperties.lua")
    c = Cursor(text)
    c.expect(r"Item\s*=\s*\{")
    rows = []
    lua_only = []
    seen = set()
    while not c.match(r"\}"):
        identifier = int(c.expect(r"\[(\d+)\]\s*=\s*\{")[1])
        if identifier in seen:
            raise ValueError("duplicate user equipment ID")
        seen.add(identifier)
        if c.match(r"\}\s*,"):
            lua_only.append({"item_id": identifier, "reason": "empty_legacy_placeholder"})
            continue
        kind = json.loads(c.expect(rf"Type\s*=\s*({STR})\s*,")[1])
        stat = c.expect(r"Stat\s*=\s*\{([^}]*)\}\s*,")[1]
        values = [int(x.strip()) if x.strip() else None for x in stat.split(",")] if stat.strip() else []
        # Scripted overrides remain Lua in the native format; do not turn
        # a script into a hard-coded numeric table.
        if c.match(r"OnStartEquip\s*=\s*function\(\s*\)"):
            c.expect(r"(?ms).*?^\s*end\s*,")
            scripted = True
        else:
            scripted = False
        combo = c.match(r"Combiitem\s*=\s*\{([^}]*)\}\s*,?")
        c.expect(r"\}\s*,")
        if scripted:
            lua_only.append({"item_id": identifier, "reason": "contains_equipment_program"})
            continue
        row = {"item_id": identifier, "kind": kind, "stat": values}
        if combo:
            row["combo_ids"] = [int(x.strip()) for x in combo[1].split(",") if x.strip()]
        rows.append(row)
    c.expect(r"Combiitem\s*=\s*\{\s*\}")
    c.done()
    assert len(rows) + len(lua_only) == len(seen)
    return {"schema_version": 1, "items": rows, "retain_lua_items": lua_only}


def parse_buffs(source, skills):
    entries = frozen_dict(source, "data/all_skill_entries.py", "all_skill_entries")
    job_rows = frozen_dict(source, "data/job_dict.py", "job_dict")
    job_tags = {row["id"]: identifier for identifier, row in job_rows.items() if identifier and row["id"]}
    if len(job_tags) != len([row for identifier, row in job_rows.items() if identifier and row["id"]]):
        raise ValueError("duplicate legacy job tag")
    skill_by_label = {row["legacy_label"]: row["skill_ids"] for row in skills["bindings"]}
    rows = []
    for label, entry in entries.items():
        if set(entry) - {"buff", "type", "code", "id", "exclusive"}:
            raise ValueError(f"unknown buff source fields: {label}")
        category = {"技能": "skill", "料理": "food"}[entry["type"]]
        raw_buff = entry["buff"]
        buff_ids = raw_buff if isinstance(raw_buff, list) else [raw_buff] if raw_buff else []
        if not all(isinstance(s, str) and s.isdecimal() for s in buff_ids):
            raise ValueError(f"invalid buff identifier: {label}")
        tags = entry.get("id", [])
        if isinstance(tags, str):
            tags = [tags]
        row = {
            "id": custom_id("buff", label),
            "legacy_label": label,
            "category": category,
            "buff_ids": [int(s) for s in buff_ids],
            "skill_ids": skill_by_label.get(label, []),
            "job_ids": [job_tags[tag] for tag in tags],
            "exclusive_groups": entry["exclusive"].split(",") if "exclusive" in entry else [],
            "effect_lines": entry["code"],
        }
        # The validated Core baseline repairs two truncated math.floor calls
        # for this exact stable buff ID. Do not mutate the frozen source.
        if row["id"] == "custom:b7feb9c47b245e509323507a1512781c":
            fixes = {
                "AddExtParam(0,106,10 + math.floor(temp)": "AddExtParam(0,106,10 + math.floor(temp))",
                "AddExtParam(0,107,10 + math.floor(temp)": "AddExtParam(0,107,10 + math.floor(temp))",
            }
            row["effect_lines"] = [fixes.get(line, line) for line in row["effect_lines"]]
        # Official TWRO item descriptions 12883 / 23899 and 14886 / 14887,
        # plus https://ro.gnjoy.com.tw/notice/notice_view.aspx?id=3932,
        # explicitly grant ALL basic stats +10 in addition to ATK/MATK +30.
        # Preserve the frozen Python source and stable IDs; correct the
        # migration output only. No trait-stat bonuses are implied.
        if row["id"] in {
            "custom:2d69467e53385de0b910cd9abfe13230",
            "custom:09b5ec0830555a2b8c6b6d561befefb8",
        }:
            if row["effect_lines"] != ["AddExtParam(1, 41, 30)", "AddExtParam(1, 200, 30)"]:
                raise ValueError("ALL-stat food source changed; review the correction")
            row["effect_lines"] = row["effect_lines"] + [
                f"AddExtParam(1, {stat}, 10)" for stat in range(103, 109)
            ]
            # The official descriptions exclude the existing mall 10/15
            # stat foods. Alchemist 20-stat foods use separate statuses.
            row["exclusive_groups"] += [
                "food_str", "food_agi", "food_vit", "food_int", "food_dex", "food_luk"
            ]
        # The same status is used by the normal/true versions and both
        # combined consumables. The source descriptions 14766, 100007,
        # 23475, 100008, 102128 document these omitted effects.
        if row["id"] == "custom:fb3943eb2d0e51618c01ddbdea14afa4":
            row["effect_lines"] = row["effect_lines"] + [
                "SubSPconsumption(5)", "SubSFCTEquipPermill(300, 0)"
            ]
        if row["id"] == "custom:6ba4053c7cbb504ba6b156ce99bae671":
            row["effect_lines"] = row["effect_lines"] + ["NoDispell(1)"]
        # TWRO 14601 / 100316: Týr's Blessing also grants HIT/FLEE+30.
        if row["buff_ids"] == [796]:
            row["effect_lines"] = row["effect_lines"] + [
                "AddExtParam(1, 49, 30)", "AddExtParam(1, 50, 30)"
            ]
        rows.append(row)
    if len(rows) != 205 or len({r["id"] for r in rows}) != len(rows):
        raise ValueError("duplicate or missing buff entries")
    assert set(skill_by_label) <= set(entries)
    # Consumables grant existing status identities, not an extra status.
    # Recovery/movement are metadata-only until a time-based model exists.
    common = ["custom:c7782f1791e257d08512112798aed0c6",
              "custom:fb3943eb2d0e51618c01ddbdea14afa4",
              "custom:6ba4053c7cbb504ba6b156ce99bae671"]
    by_status = {status: row["id"] for row in rows for status in row["buff_ids"]}
    presets = [
        {"item_id": 102128, "label": "濃縮buff藥水", "seconds": 3600,
         "member_ids": common,
         "unmodeled_effects": [{"kind": "movement_speed", "label": "移動速度上升",
                                "item_id": None, "seconds": 600}]},
        {"item_id": 100906, "label": "強化料理濃縮液", "seconds": 3600,
         "member_ids": common + [by_status[685], by_status[796]],
         "unmodeled_effects": [
             {"kind": "periodic_hp_recovery", "label": "小型生命水", "item_id": 14534, "seconds": 3600},
             {"kind": "periodic_hp_recovery", "label": "中型生命水", "item_id": 14535, "seconds": 3600},
             {"kind": "periodic_hp_recovery", "label": "神聖生命水", "item_id": 12832, "seconds": 3600},
             {"kind": "periodic_sp_recovery", "label": "小型魔力藥水", "item_id": 23203, "seconds": 3600},
             {"kind": "movement_speed", "label": "移動速度上升", "item_id": None, "seconds": 3600},
         ]},
    ]
    return {"schema_version": 1, "entries": rows, "selection_presets": presets}


def monster_aliases(source):
    # Read literal transport label aliases from the frozen Python parser.
    # No Python function or source expression executes.
    tree = ast.parse(read_text(source / "ro_core.py"))
    parser = next(n for n in tree.body if isinstance(n, ast.FunctionDef)
                  and n.name == "stage18_parse_monster_payload")
    return {
        group: ast.literal_eval(next(
            n.value for n in parser.body if isinstance(n, ast.Assign)
            and any(isinstance(t, ast.Name) and t.id == group + "_aliases"
                    for t in n.targets)
        ))
        for group in ("element", "size", "race", "class")
    }


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def source_sha(source, relative):
    # Git blobs provide canonical source bytes across Windows/Linux checkout
    # newline handling. Reject changed source files; the migration is frozen.
    check = subprocess.run(["git", "-C", str(source), "diff", "--quiet", "HEAD", "--", relative], check=False)
    if check.returncode != 0:
        raise ValueError(f"source differs from committed baseline: {relative}")
    with subprocess.Popen(["git", "-C", str(source), "show", "HEAD:" + relative], stdout=subprocess.PIPE) as process:
        digest = hashlib.file_digest(process.stdout, "sha256").hexdigest()
        if process.wait() != 0:
            raise ValueError(f"missing source blob: {relative}")
        return digest


def dumps(value):
    return json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False) + "\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, default=ROOT)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    source = args.source.resolve()
    skill_data = parse_skill(source)
    outputs = {
        "skill_triggers.json": skill_data,
        "buff_entries.json": parse_buffs(source, skill_data),
        "attack_triggers.json": parse_attack(source),
        "equipment_overrides.json": parse_equipment(source),
        "monster_aliases.json": monster_aliases(source),
    }
    # The single runtime Buff catalog retains the independently reviewed
    # custom records in the same Entry schema. Only its frozen-source entries
    # and presets are regenerated from Python/Lua.
    current_buffs = json.loads((OUT / "buff_entries.json").read_text(encoding="utf-8"))
    for key in ("category_overrides", "custom_entries", "job_movement"):
        outputs["buff_entries.json"][key] = current_buffs[key]
    original_equipment = read_text(source / "data/USER_EquipmentProperties.lua")
    script = re.search(r"(?ms)^  \[410211\] = \{.*?^  \},", original_equipment)
    if not script:
        raise ValueError("scripted equipment override not found")
    lua_bytes = ("Item = {\n" + script[0] + "\n}\nCombiitem = {\n}\n").encode("utf-8")
    lua_path = HERE / "data/lua/custom/equipment_overrides.lua"
    if args.check:
        if lua_path.read_bytes() != lua_bytes:
            raise ValueError("custom Lua override mismatch")
    else:
        lua_path.parent.mkdir(parents=True, exist_ok=True)
        lua_path.write_bytes(lua_bytes)
    # Current validated ruleset; no fake regional version or hard-coded
    # external data duplication. Relative paths resolved by the future IO loader.
    # Independent checked-in profiles carry their own source evidence (e.g.
    # the official skill-tree capture, original job names and confirmed legacy
    # attachment scopes). They are not regenerated by the frozen Python
    # migration, but must be covered by the same deterministic asset manifest.
    supplemental = [
        "skill_tree_profile.json", "placement_profiles.json",
        "legacy_job_names.json", "legacy_confirmed_attachments.json",
        "roc_job_codes.json", "damage_job_prefixes.json",
    ]
    files = ["combat_tables.json", "jobs.json", "job_status.json", *outputs, *supplemental]
    on_disk = {path.name for path in OUT.glob("*.json")} - {"rulesets.json"}
    missing = set(files) - set(outputs) - on_disk
    unregistered = on_disk - set(files)
    if missing or unregistered:
        raise ValueError(f"ruleset inventory mismatch: missing={sorted(missing)}, unregistered={sorted(unregistered)}")
    inputs = [
        "data/USER_SkillTriggers.lua", "data/USER_AttackTriggers.lua",
        "data/USER_EquipmentProperties.lua", "data/USER_iteminfo_new.lua", "data/skillneme.csv",
        "data/all_skill_entries.py", "data/job_dict.py", "ro_core.py",
    ]
    def data_hash(name):
        return hashlib.sha256(dumps(outputs[name]).encode()).hexdigest() if name in outputs else sha(OUT / name)
    raw_names = [
        "EquipmentProperties.lua", "iteminfo_new.lua", "ItemDBNameTbl.lua", "EnchantList.lua",
        "EnchantName.lua", "AddRandomOptionNameTable.lua", "ItemReformSystem.lua",
        "EFSTIDs.lua", "enumvar.lua", "SkillDescript.lub", "SkillInfoList.lub",
        "lapineupgradebox.lub", "navi_map_tw.lub", "navi_mob_tw.lub", "packageitem.lua",
        "runeSystem_table.lua", "rune_desc.lua", "rune_info.lua", "runeset_desc.lua",
        "runeset_info.lua", "runesystemid.lua", "skillbuff.lua", "skilldelaylist.lua",
        "skilltreeview.lub", "stateiconinfo.lua",
    ]
    manifest = {
        "schema_version": 1,
        "default_ruleset_id": "twro-frozen-699d06cb",
        "profiles": [{
            "id": "twro-frozen-699d06cb", "region": "TWRO", "revision": BASELINE,
            "catalogs": {name.removesuffix(".json"): {"path": name, "sha256": data_hash(name)} for name in files},
            "migration_sources": [{"path": name, "sha256": source_sha(source, name)} for name in inputs],
            "custom_lua": [{"path": "lua/custom/equipment_overrides.lua", "sha256": hashlib.sha256(lua_bytes).hexdigest()}],
            "original_client_sources": [
                {"repository_path": "data/" + name, "runtime_path": "lua/official/" + name,
                 "sha256": source_sha(source, "data/" + name)}
                for name in raw_names
            ],
        }],
    }
    outputs["rulesets.json"] = manifest
    for name, data in outputs.items():
        expected = dumps(data).encode("utf-8")
        path = OUT / name
        if args.check:
            if path.read_bytes() != expected:
                raise ValueError(f"stale or mismatched data asset: {name}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(expected)
    print(f"skill bindings={len(outputs['skill_triggers.json']['bindings'])}; skill rules={len(outputs['skill_triggers.json']['rules'])}; "
          f"attack items={len(outputs['attack_triggers.json']['items'])}; attack rules={sum(len(x['rules']) for x in outputs['attack_triggers.json']['items'])}; "
          f"static equipment overrides={len(outputs['equipment_overrides.json']['items'])}; buff entries={len(outputs['buff_entries.json']['entries'])}; "
          f"retained Lua entries={len(outputs['equipment_overrides.json']['retain_lua_items'])}")
    print("generated data and frozen attack semantics verified")


if __name__ == "__main__":
    main()
