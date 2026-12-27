"""Seeded differential testing of the ordinary multi-equipment execution pass.

The persisted case has numeric IDs, not translated names. This is deliberately
not the still-unported character-stat, skill-buff or final damage calculator.
"""
import argparse
import copy
import json
from itertools import chain
import math
import random
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

from evaluation_reference import Trace, instrument, script_body

HERE = Path(__file__).resolve().parent
BASELINE = "699d06cb35eac5f1b1651f56493b8877d01a3273"
SLOTS = {10: "頭上", 2: "鎧甲", 4: "右手(武器)", 5: "披肩",
         6: "鞋子", 7: "飾品右", 8: "飾品左",
         30: "影子鎧甲", 31: "影子手套", 32: "影子盾牌",
         33: "影子鞋子", 34: "影子耳環右", 35: "影子墬子左"}
BASE_LEVEL = 275
# Explicitly reviewed local aliases for the frozen fourth-job families. A
# specific predecessor name *without* 系/系列 is not treated as an upgrade.
FAMILIES = {
    "劍士": {4252, 4258}, "魔法師": {4255, 4261}, "弓箭手": {4257, 4263, 4264},
    "弓劍手": {4257, 4263, 4264}, "服事": {4256, 4262},
    "商人": {4253, 4259}, "盜賊": {4254, 4260},
    "盧恩騎士": {4252}, "機械工匠": {4253}, "十字斬首者": {4254},
    "咒術士": {4255}, "大主教": {4256}, "遊俠": {4257},
    "皇家禁衛隊": {4258}, "基因學者": {4259}, "魅影追蹤者": {4260},
    "妖術師": {4261}, "修羅": {4262}, "宮廷樂師": {4263}, "浪姬舞者": {4264},
    "神槍手": {4306}, "忍者": {4304, 4305}, "超級初學者": {4307},
    "召喚師": {4308}, "喵族": {4308}, "拳皇": {4302}, "悟靈士": {4303},
}
UNRELEASED_JOBS = {4355}
COLOR = re.compile(r"\^[0-9a-fA-F]{6}")
JOB_FIELD = re.compile(r"^\s*(?:裝備職業|可裝備職業|適用職業|裝備|職業)\s*[:：]\s*(.*?)\s*$")
LEVEL_FIELD = re.compile(r"^\s*(?:要求等級|需求等級|限制等級|裝備等級|BaseLv)\s*[:：]\s*(\d+)\s*$", re.I)


def description(info):
    return [COLOR.sub("", line).strip() for line in info.get("description", [])]


def allowed_jobs(info, jobs):
    """Fail closed on ambiguous restrictions; only use positively matched fields."""
    names = {row["name"]: {job} for job, row in jobs.items()}
    aliases = {**names, "全職業": set(jobs), "所有職業": set(jobs),
               "初學者以外的全職業": set(jobs) - {4307},
               "除了初學者之外,全職業": set(jobs) - {4307}}
    for name, ids in FAMILIES.items():
        for suffix in ("系", "系列"):
            aliases[name + suffix] = ids & jobs.keys()
    fields = [match[1] for line in description(info) if (match := JOB_FIELD.fullmatch(line))]
    if not fields:
        return set()
    allowed = set(jobs)
    for field in fields:
        field = field.strip()
        if field in aliases:
            allowed &= aliases[field]
            continue
        parts = [part.strip() for part in re.split(r"[/／、,，]", field)]
        if not parts or any(part not in aliases for part in parts):
            return set()
        allowed &= set().union(*(aliases[part] for part in parts))
    return allowed


def level_allowed(info):
    lines = description(info)
    fields = [line for line in lines if re.match(
        r"^\s*(?:要求等級|需求等級|限制等級|裝備等級|BaseLv)\s*[:：]", line, re.I)]
    # No unknown requirement format is silently considered a match.
    return all((match := LEVEL_FIELD.fullmatch(line)) and int(match[1]) <= BASE_LEVEL
               for line in fields)


def item_levels(block):
    kind = re.search(r'Type\s*=\s*"([^"]+)"', block)
    stat = re.search(r'Stat\s*=\s*\{([^}]*)\}', block, re.S)
    if not kind or not stat:
        return 0
    try:
        values = [int(v.strip()) for v in stat[1].split(",") if v.strip()]
        index = {"armor": 10, "Mweapon": 10, "Rweapon": 8}.get(kind[1])
        return values[index] if index is not None else 0
    except (IndexError, ValueError):
        return 0

REFINES = (0, 4, 5, 7, 9, 10, 11, 12, 13, 14, 15, 17, 18, 19, 20)


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(path)


def slot_ids(piece):
    return [piece["item"], *filter(None, piece["cards"]), *filter(None, piece["enchants"])]


def assign_slots(members, locations, chosen=None):
    """Find a distinct-slot placement of all required primary equipment."""
    chosen = {} if chosen is None else chosen
    if not members:
        return chosen
    item = min(members, key=lambda value: (len(locations[value]), value))
    for slot in locations[item]:
        if slot not in chosen:
            result = assign_slots(members - {item}, locations, {**chosen, slot: item})
            if result is not None:
                return result
    return None


class Generator:
    def __init__(self, oracle):
        self.oracle = oracle
        self.jobs = {int(job): row for job, row in oracle.runtime.data.job_dict.items()
                     if int(job) and int(job) not in UNRELEASED_JOBS and row.get("name")}
        self.gear = {job: defaultdict(list) for job in self.jobs}
        self.cards = defaultdict(list)
        self.gear_locations = {}
        self.card_locations = {}
        self.item_jobs = {}
        self.holes = {}
        self.info = oracle.runtime.data.parsed_items
        for item, info in sorted(self.info.items()):
            if item not in oracle.blocks or not level_allowed(info):
                continue
            kind, allowed = oracle.core.iteminfo_restriction(info)
            slots = [slot for slot, part in SLOTS.items() if part in allowed]
            if kind == "equipment":
                jobs = allowed_jobs(info, self.jobs)
                slots = [slot for slot in slots if not oracle.core.iteminfo_slot_error(
                    info, SLOTS[slot], strict=True)]
                if not jobs or not slots:
                    continue
                self.item_jobs[item] = jobs
                self.gear_locations[item] = slots
                self.holes[item] = min(int(info.get("slot", 0)), 4)
                for job in jobs:
                    for slot in slots:
                        self.gear[job][slot].append(item)
            elif kind == "card":
                # Card metadata describes attachment location, not a learned
                # skill or an equipment occupation. Exclude unidentified slots.
                slots = [slot for slot in slots if not oracle.core.iteminfo_slot_error(
                    info, SLOTS[slot], "卡片1", strict=True)]
                if any(re.match(r"^(?:裝備職業|可裝備職業|適用職業|職業)\s*[:：]", line)
                       for line in description(info)):
                    continue  # until explicit card occupation restrictions are mapped
                if slots:
                    self.card_locations[item] = slots
                    for slot in slots:
                        self.cards[slot].append(item)

        self.active_jobs = sorted(job for job in self.jobs if len(self.gear[job]) >= 2)
        self.hosts = {}
        self.interesting = {}
        for job, pools in self.gear.items():
            for slot, items in pools.items():
                self.interesting[job, slot] = [
                    item for item in items if re.search(
                        r"\b(?:if|EnableSkill|GetSkillLevel|GetItemIDLocation)\b", oracle.scripts[item][1])
                ]
                for holes in range(1, 5):
                    self.hosts[job, slot, holes] = [item for item in items if self.holes[item] >= holes]

        # Enumerate frozen set rules first, including pure-card and mixed
        # sets. A candidate only exists when every member can be placed.
        self.combos = defaultdict(list)
        seen = set()
        known = self.gear_locations.keys() | self.card_locations.keys()
        for source, block in sorted(oracle.blocks.items()):
            if source not in known:
                continue
            for combo in oracle.core.extract_combi_ids(block):
                if (combo, source) in seen or combo not in oracle.blocks:
                    continue
                seen.add((combo, source))
                requirements = set(oracle.core.extract_combo_items(oracle.blocks[combo]))
                members = requirements | {source}
                if not requirements or not members <= known:
                    continue
                primary = members & self.gear_locations.keys()
                attachments = members & self.card_locations.keys()
                jobs = set(self.active_jobs)
                for item in primary:
                    jobs &= self.item_jobs[item]
                for job in sorted(jobs):
                    if any(entry[0] == job for entry in self.combos[combo]):
                        continue
                    placement = self.place_set(job, primary, attachments)
                    if placement is not None:
                        gear, card_plan = placement
                        self.combos[combo].append((job, gear, card_plan))
        self.combos = {combo: placements for combo, placements in self.combos.items() if placements}
        if not self.combos:
            raise ValueError("no legally placeable frozen sets")
        if not self.active_jobs:
            raise ValueError("no supported occupation has enough compatible equipment")
        print("Legal pools:", {job: sum(map(len, self.gear[job].values())) for job in self.active_jobs},
              "eligible sets:", len(self.combos), flush=True)

    def place_set(self, job, primary, attachments, gear=None):
        gear = {} if gear is None else gear
        if not primary:
            cards = self.place_cards(job, gear, attachments)
            return self.place_hosts(job, gear, cards) if cards is not None else None
        item = min(primary, key=lambda value: (len(self.gear_locations[value]), value))
        for slot in self.gear_locations[item]:
            if slot not in gear:
                result = self.place_set(job, primary - {item}, attachments, {**gear, slot: item})
                if result is not None:
                    return result
        return None

    def place_cards(self, job, gear, remaining, assigned=None):
        assigned = {} if assigned is None else assigned
        if not remaining:
            return assigned if self.place_hosts(job, gear, assigned) is not None else None
        item = min(remaining, key=lambda value: (len(self.card_locations[value]), value))
        for slot in self.card_locations[item]:
            cards = assigned.get(slot, []) + [item]
            if slot in gear:
                if len(cards) > self.holes[gear[slot]]:
                    continue
            elif not self.hosts.get((job, slot, len(cards))):
                continue
            result = self.place_cards(job, gear, remaining - {item}, {**assigned, slot: cards})
            if result is not None:
                return result
        return None

    def place_hosts(self, job, gear, cards):
        # If a card set needs host equipment, reserve concrete non-conflicting
        # hosts now, not during random filler selection.
        missing = sorted(cards.keys() - gear.keys())
        if not missing:
            return gear, cards
        slot = min(missing, key=lambda value: (len(self.hosts.get(
            (job, value, len(cards[value])), [])), value))
        for item in self.hosts.get((job, slot, len(cards[slot])), []):
            if item not in gear.values():
                result = self.place_hosts(job, {**gear, slot: item}, cards)
                if result is not None:
                    return result
        return None

    def case(self, seed, index, rng, targeted=None):
        # Set-first: choose a complete legal placement and then fill open slots.
        forced, forced_cards = {}, {}
        if targeted is not None:
            job, forced, forced_cards = rng.choice(self.combos[targeted])
        else:
            job = rng.choice(self.active_jobs)
        if job not in self.active_jobs:
            raise ValueError("targeted occupation has insufficient equipment pools")
        pools = self.gear[job]
        selected = set(forced) | set(forced_cards)
        available = sorted(pools)
        selected.update(rng.sample(available, rng.randint(2, len(available))))
        gear = []
        reserved = set(forced.values())
        used_items = set()
        reserved_cards = {card for cards in forced_cards.values() for card in cards}
        used_cards = set()
        for slot in sorted(selected):
            required = forced_cards.get(slot, [])
            pool = self.hosts.get((job, slot, len(required)), []) if required else pools[slot]
            interesting = self.interesting[job, slot] if not required else []
            if interesting and rng.random() < .65:
                pool = interesting
            if slot in forced:
                item = forced[slot]
            else:
                pool = [candidate for candidate in pool if candidate not in reserved | used_items]
                if not pool:
                    pool = [candidate for candidate in (self.hosts.get((job, slot, len(required)), [])
                            if required else pools[slot]) if candidate not in reserved | used_items]
                if not pool:
                    if required:
                        raise ValueError("card host conflicts with another slot")
                    continue
                item = rng.choice(pool)
            used_items.add(item)
            info = self.info[item]
            lines = " ".join(description(info))
            level = item_levels(self.oracle.blocks[item])
            refinable = (slot not in (7, 8) and not re.search(r"不可精煉|無法精煉|不能精煉", lines)
                         and ("精煉" in lines or level >= 1))
            refine = rng.choice(REFINES) if refinable else 0
            gradable = (slot < 30 and refinable and level == (5 if slot == 4 else 2)
                        and not re.search(r"不可階級|無法階級|不可升階", lines) and "階級" in lines)
            grade = rng.randrange(5) if gradable else 0
            cards = list(required)
            used_cards.update(required)
            for _ in range(self.holes[item] - len(cards)):
                candidates = [card for card in self.cards[slot] if card not in reserved_cards | used_cards]
                card = rng.choice(candidates) if candidates and rng.random() < .6 else None
                if card is not None:
                    used_cards.add(card)
                cards.append(card)
            gear.append({"slot": slot, "item": item, "refine": refine, "grade": grade,
                         "cards": cards, "enchants": []})
        rng.shuffle(gear)
        # All jobs/lineages come from the frozen job dictionary. Only legal
        # unspent learned-skill state until the skill-point allocator is wired.
        base = [rng.choice((1, 30, 60, 90, 100)) for _ in range(6)]
        traits = [rng.choice((0, 5, 10, 15)) for _ in range(6)]
        job_bonus = self.jobs[job]["TJobMaxPoint"]
        get_values = {11: BASE_LEVEL, 12: 60, 19: job}
        variables = {"target_element": rng.randrange(10), "premium_pc_cafe": 0}
        for index_, (stat, value) in enumerate(zip(
                ("STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT"),
                base + traits)):
            get_values[(32 + index_) if index_ < 6 else (249 + index_)] = value
            for prefix, amount in (("base", value), ("job", job_bonus[index_]),
                                   ("equip", 0), ("base_equip", value + job_bonus[index_]),
                                   ("total", value + job_bonus[index_])):
                variables[f"{prefix}_{stat}"] = amount
        case = {"schema": "ro-equipment-fuzz-v1", "baseline": BASELINE,
                "seed": seed, "index": index, "targeted_combo": targeted, "job_id": job,
                "equipment": gear, "get_values": get_values, "variables": variables,
                "enabled_skills": {}, "used_skills": [], "pure_jobs": self.jobs[job]["GetPureJob"]}
        self.validate(case)
        return case

    def validate(self, case):
        job = case["job_id"]
        if case["get_values"].get(19, case["get_values"].get("19")) != job or case["pure_jobs"] != self.jobs[job]["GetPureJob"]:
            raise ValueError("occupation or lineage mismatch")
        slots = set()
        equipped = set()
        for piece in case["equipment"]:
            slot, item = piece["slot"], piece["item"]
            if slot in slots or item not in self.gear[job][slot]:
                raise ValueError(f"illegal equipment {item} in {slot} for {job}")
            slots.add(slot)
            equipped.add(item)
            if len(piece["cards"]) != self.holes[item] or piece["enchants"]:
                raise ValueError("invalid card hole count or unverified enchant")
            for card in filter(None, piece["cards"]):
                if card not in self.cards[slot] or self.oracle.core.iteminfo_slot_error(
                        self.info[card], SLOTS[slot], "卡片1", equipped_item=self.info[item]):
                    raise ValueError(f"invalid card {card} in {slot}")
                equipped.add(card)
        target = case["targeted_combo"]
        if target is not None:
            required = self.oracle.core.extract_combo_items(self.oracle.blocks[target])
            active = any(target in self.oracle.core.extract_combi_ids(self.oracle.blocks[item])
                         for item in equipped)
            if not active or not required <= equipped:
                raise ValueError(f"targeted set {target} is not active")


class Oracle:
    def __init__(self, frozen):
        sys.path.insert(0, str(frozen))
        import ro_core as core
        self.core = core
        self.runtime = core.build_production_core_runtime(frozen / "data")
        self.blocks = {}
        for name in ("EquipmentProperties.lua", "USER_EquipmentProperties.lua"):
            self.blocks.update(core.parse_equipment_blocks(
                (frozen / "data" / name).read_text(encoding="utf-8-sig"), verbose=False))
        self.scripts = {item: script_body(block) for item, block in self.blocks.items()}
        self.trace = Trace()
        self.parser = instrument(core, self.trace)
        self.collisions = {}
        for rule in json.loads((HERE / "fixtures" / "legacy_key_collisions.json").read_text(encoding="utf-8")):
            keys = {tuple(key) for key in rule["typed_keys"]}
            if rule["baseline"] != BASELINE or len(keys) < 2:
                raise ValueError("invalid legacy collision record")
            # Validate against the actual frozen lookup, not just a copied label.
            for key in keys:
                match = re.fullmatch(r"Selected\(Skill, (\d+)\)", key[1])
                if not match or key[0] != "Damage(SkillEquipment)":
                    raise ValueError("unreviewed collision kind")
                skill = int(match[1])
                expected = f"技能【{self.runtime.data.skill_map[skill]}】傷害(裝備段)"
                if (expected, "%") != tuple(rule["legacy_key"]):
                    raise ValueError("frozen skill name changed")
            self.collisions[tuple(rule["legacy_key"])] = keys

    def run(self, case):
        core = self.core
        ctx = core.CalculationContext(
            variables=dict(case["variables"]),
            enabled_skill_levels={int(k): v for k, v in case["enabled_skills"].items()},
            used_skill_levels=dict.fromkeys(case["used_skills"], True),
            pure_jobs=list(case["pure_jobs"]),
        )
        get_values = {int(k): v for k, v in case["get_values"].items()}
        refine = {piece["slot"]: piece["refine"] for piece in case["equipment"]}
        grades = {piece["slot"]: piece["grade"] for piece in case["equipment"]}
        ctx.slot_grades.update(grades)

        # Independently read frozen Stat metadata, matching the Python
        # _prepare_equipment_context schema without a name lookup.
        for piece in case["equipment"]:
            slot, item = piece["slot"], piece["item"]
            ctx.slot_item_id_map[slot] = item
            block = self.blocks[item]
            kind = re.search(r'Type\s*=\s*"([^"]+)"', block)
            stat = re.search(r'Stat\s*=\s*\{([^}]*)\}', block, re.S)
            if kind and stat:
                metadata = dict(zip(self.runtime.data.stat_name_sets.get(kind[1], []),
                                    (int(value.strip()) for value in stat[1].split(",") if value.strip())))
                ctx.weapon_level_map[slot] = metadata.get("武器等級", 0)
                ctx.armor_level_map[slot] = metadata.get("防具等級", 0)
                ctx.weapon_type_map[slot] = metadata.get("武器類型", 0)

        dependencies = core.fork_core_dependencies(self.runtime.core.dependencies)

        def run(slot, item, combo=False):
            offset, body = self.scripts[item]
            self.trace.reset(offset)
            lines = self.parser(body, refine, get_values, grades if combo else grades[slot],
                                self.runtime.data.unit_map, self.runtime.data.size_map,
                                self.runtime.data.effect_map, hide_unrecognized=False,
                                current_location_slot=slot, context=ctx, dependencies=dependencies)
            return {"slot": slot, "item": item, "combo": combo, "steps": self.trace.export(),
                    "lines": lines}

        prepass = []
        seen = set()
        for piece in case["equipment"]:
            for item in slot_ids(piece):
                marker = (piece["slot"], item)
                if marker not in seen:
                    seen.add(marker)
                    prepass.append(run(*marker))
        effects = [run(piece["slot"], item) for piece in case["equipment"] for item in slot_ids(piece)]
        owners = {}
        for piece in sorted(case["equipment"], key=lambda entry: (entry["slot"] != 4, entry["slot"])):
            for item in slot_ids(piece):
                owners.setdefault(item, piece["slot"])
        activated = set()
        for item in sorted(owners, key=lambda value: (owners[value] != 4, value)):
            for combo in core.extract_combi_ids(self.blocks[item]):
                if combo not in activated and combo in self.blocks and core.extract_combo_items(self.blocks[combo]) <= owners.keys():
                    activated.add(combo)
                    effects.append(run(owners[item], combo, True))
        return {"prepass": prepass, "effects": effects,
                "enabled_skills": ctx.enabled_skill_levels,
                "used_skills": sorted(ctx.used_skill_levels)}

    def numeric_entry(self, line, combo):
        """Read the exact legacy numeric ingress rule (test oracle only)."""
        if combo:
            entries = {}
            self.core._add_combo_effect_lines_legacy(entries, [line], "")
            for key, values in entries.items():
                return key, values[0][0]
            return None
        parsed = self.core.try_extract_effect(line)
        return ((self.core.normalize_effect_key(parsed[0]), parsed[2]), parsed[1]) if parsed else None


class Probe:
    def __init__(self, path):
        self.process = subprocess.Popen([str(path)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        encoding="utf-8", text=True, bufsize=1)

    def run(self, case):
        self.process.stdin.write(json.dumps(case, ensure_ascii=True) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        if not line:
            raise RuntimeError(f"Rust probe terminated: {self.process.poll()}")
        return json.loads(line)

    def close(self):
        self.process.stdin.close()
        status = self.process.wait(timeout=60)
        if status:
            raise RuntimeError(f"Rust probe exit {status}")


def difference(category, expected, actual, **location):
    return {"category": category, "expected": expected, "actual": actual, **location}


def reviewed_combo_skill_ingress(oracle, output, step, typed, legacy_entry):
    """Recognize only the proven fallback-name digit truncation, with ID proof.

    The frozen combo regex stops at the first numeric substring. A fallback
    label "技能【技能ID 2484】傷害(裝備段) +0%" therefore becomes the *flat*
    key "技能【技能ID" with value 2484. The ordinary parser extracts the
    actual percentage. Apply this projection only if the current frozen
    opcode, operand, lookup, broken legacy entry and correct entry all agree.
    """
    if step["opcode"] not in ("AddDamage_SKID", "SubDamage_SKID") or len(step["value"]) != 3:
        return None
    direction, skill, _ = step["value"]
    if direction != 1 or not isinstance(skill, int) or skill in oracle.runtime.data.skill_map:
        return None
    if typed != ("Damage(SkillEquipment)", f"Selected(Skill, {skill})", "Outgoing", "Percent"):
        return None
    label = f"技能【技能ID {skill}】傷害(裝備段)"
    if not re.fullmatch(re.escape(label) + r" [+-]?[0-9]+(?:\.[0-9]+)?%", output):
        return None
    if legacy_entry != (("技能【技能ID", ""), skill):
        return None
    correct = oracle.numeric_entry(output, False)
    if correct is None or correct[0] != (label, "%"):
        return None
    return correct


def reviewed_negative_skill_sp_ingress(oracle, output, step, typed, legacy_entry):
    """Frozen AddSkillSP emits a literal '+' before a negative operand.
    Verify the exact malformed name key and signed value before projecting it.
    Only the proven ordinary-equipment case is accepted; not combo ingress.
    """
    if step["opcode"] != "AddSkillSP" or len(step["value"]) != 2:
        return None
    skill, value = step["value"]
    if type(skill) is not int or type(value) is not int or value >= 0:
        return None
    name = oracle.runtime.data.skill_map.get(skill)
    if name is None or typed != ("SpConsumption", f"Selected(Skill, {skill})", "Neutral", "Flat"):
        return None
    label = f"技能【{name}】SP消耗"
    if output != f"{label} +{value}" or legacy_entry != ((label + " +", ""), value):
        return None
    correct = oracle.numeric_entry(f"{label} {value}", False)
    if correct != ((label, ""), value):
        return None
    return correct


def compare(oracle, expected, actual, deviations):
    if "error" in actual:
        return difference("rust-error", None, actual["error"])
    labels = {}
    reverse = defaultdict(set)
    grants = {}
    collision_terms = defaultdict(list)
    collision_order = defaultdict(list)
    ingress_repairs = defaultdict(lambda: defaultdict(list))
    ingress_records = []

    def link(typed, legacy, site):
        if labels.setdefault(typed, legacy) != legacy:
            return difference("bucket-identity", legacy, typed, **site)
        peers = reverse[legacy]
        if peers - {typed} and not (peers | {typed}) <= oracle.collisions.get(legacy, set()):
            return difference("bucket-identity", legacy, typed, peers=sorted(peers), **site)
        peers.add(typed)
        return None
    for phase in ("prepass", "effects"):
        left, right = expected[phase], actual[phase]
        identity = lambda entry: (entry["slot"], entry["item"], entry["combo"])
        if list(map(identity, left)) != list(map(identity, right)):
            return difference("execution-order", list(map(identity, left)), list(map(identity, right)), phase=phase)
        for program_index, (exp, got) in enumerate(zip(left, right)):
            where = {key: exp[key] for key in ("slot", "item", "combo")}
            where["phase"] = phase
            report = got["report"]
            want = [[step["line"], step["kind"], step["value"]] for step in exp["steps"]]
            have = report["steps"]
            if want != have:
                for index in range(max(len(want), len(have))):
                    a = want[index] if index < len(want) else None
                    b = have[index] if index < len(have) else None
                    if a != b:
                        return difference("trace", a, b, line=(a or b)[0], **where)
            events = defaultdict(list)
            for event in report["events"]:
                events[event["line"]].append(event)
            diagnostics = {entry["line"]: entry for entry in report["diagnostics"]}
            for step in exp["steps"]:
                if step["kind"] != "call":
                    continue
                line = step["line"]
                site = {**where, "line": line}
                rows = events[line]
                errors = [out for out in step["output"] if any(token in out for token in
                          ("無法解析", "無法計算", "無法辨識", "已跳過"))]
                if errors or line in diagnostics:
                    # A matched unsupported case is not a complete loadout.
                    return difference("incomplete-execution", errors, diagnostics.get(line), **site)
                states = [row["state"] for row in rows if "state" in row]
                if step["state"] != states:
                    return difference("state", step["state"], states, **site)
                display = [row for row in rows if row.get("display")]
                if len(step["output"]) != len(display):
                    return difference("output-count", step["output"], display, **site)
                scalars = [row["scalar"] for row in rows if "scalar" in row]
                if scalars and step["scalars"] != scalars:
                    return difference("scalar", step["scalars"], scalars, **site)
                if phase != "effects":
                    continue
                for state in step["state"]:
                    if state[0] == "grant":
                        grants[state[1]] = max(grants.get(state[1], state[2]), state[2])
                for row, output in zip(display, step["output"]):
                    if "bucket" not in row:
                        continue
                    typed = tuple(row["bucket"])
                    entry = oracle.numeric_entry(output, exp["combo"])
                    if entry is None:
                        return difference("legacy-numeric-ingress", output, typed, **site)
                    if exp["combo"]:
                        corrected = reviewed_combo_skill_ingress(oracle, output, step, typed, entry)
                        category = "reviewed-legacy-combo-ingress"
                    else:
                        corrected = reviewed_negative_skill_sp_ingress(oracle, output, step, typed, entry)
                        category = "reviewed-legacy-negative-skill-sp-ingress"
                    if corrected is not None:
                        ingress_repairs[program_index][output].append(corrected)
                        ingress_records.append({
                            "category": category,
                            "legacy": entry[0], "legacy_value": entry[1],
                            "correct_key": corrected[0], "correct_value": corrected[1],
                            "typed": typed, "output": output, **site})
                        entry = corrected
                    legacy, value = entry
                    mismatch = link(typed, legacy, site)
                    if mismatch:
                        return mismatch
                    if typed in oracle.collisions.get(legacy, set()):
                        # Prove the split by the frozen call operand and source
                        # value, rather than trusting a Rust-generated target.
                        if (step["opcode"] not in ("AddDamage_SKID", "SubDamage_SKID")
                                or len(step["value"]) != 3
                                or typed[1] != f"Selected(Skill, {step['value'][1]})"):
                            return difference("collision-target-id", step["value"], typed, **site)
                        collision_terms[typed].append(value)
                        collision_order[legacy].append(value)
                for row in rows:
                    if row.get("state", [None])[0] == "cooldown":
                        skill = row["state"][1]
                        name = oracle.runtime.data.skill_map.get(skill, f"技能ID {skill}")
                        typed = tuple(row["bucket"])
                        legacy = (f"技能【{name}】冷卻時間", "秒")
                        mismatch = link(typed, legacy, site)
                        if mismatch:
                            return mismatch
            if diagnostics:
                return difference("incomplete-execution", None, diagnostics, **where)
    for field in ("enabled_skills", "used_skills"):
        a, b = expected[field], actual[field]
        if field == "enabled_skills":
            b = {int(k): v for k, v in b.items()}
        else:
            b = sorted(b)
        if a != b:
            return difference(field, a, b)
    # Independent legacy dictionary; combo ingress deliberately uses its own
    # original regex instead of silently pretending it equals ordinary gear.
    legacy_effect_dict = {}
    effect_dict = {}
    for index, program in enumerate(expected["effects"]):
        add = oracle.core._add_combo_effect_lines_legacy if program["combo"] else oracle.core.add_effect_lines
        add(legacy_effect_dict, program["lines"], str(index))
        for line in program["lines"]:
            if ingress_repairs[index][line]:
                # Keep the true name-key output separately; replace only
                # the exact traced malformed source line in the projection.
                key, value = ingress_repairs[index][line].pop(0)
                effect_dict.setdefault(key, []).append((value, str(index)))
            else:
                add(effect_dict, [line], str(index))
    if any(count for repairs in ingress_repairs.values() for count in repairs.values()):
        return difference("reviewed-ingress-unmatched-source", None, dict(ingress_repairs))
    for entry in ingress_records:
        entry["legacy_bucket_terms"] = [value for value, _ in legacy_effect_dict[entry["legacy"]]]
        deviations.append(entry)
    total = actual["aggregate"]
    if "error" in total:
        return difference("aggregation-error", None, total["error"])
    actual_grants = {int(skill): level for skill, level in total["grants"].items()}
    if actual_grants != grants:
        return difference("aggregation-grants", grants, actual_grants)
    buckets = {tuple(bucket["key"]): bucket for bucket in total["totals"]}
    if buckets.keys() != labels.keys():
        return difference("aggregation-keys", sorted(labels), sorted(buckets))
    for key, label in labels.items():
        legacy_terms = [value for value, _ in effect_dict.get(label, [])]
        if len(reverse[label]) > 1:
            # The frozen name-key total itself remains recorded and checked.
            # Only this reviewed ID collision is projected back into separate
            # buckets using the frozen source events, never a guessed ID.
            if collision_order[label] != legacy_terms:
                return difference("collision-legacy-ingress", legacy_terms,
                                  collision_order[label], key=key, legacy=label)
            terms = collision_terms[key]
            if not any(entry["legacy"] == label for entry in deviations):
                deviations.append({"category": "reviewed-legacy-name-collision", "legacy": label,
                                   "legacy_terms": legacy_terms, "legacy_total": sum(legacy_terms),
                                   "typed_terms": [{"key": typed, "terms": collision_terms[typed]}
                                                   for typed in sorted(reverse[label])]})
        else:
            terms = legacy_terms
        bucket = buckets[key]
        if terms != bucket["terms"]:
            return difference("aggregation-terms", terms, bucket["terms"], key=key, legacy=label)
        if key[0] != "SkillCooldown":
            value = None
            for term in terms:
                value = oracle.core._combine_effect_value(*label, value, term)
            raw = bucket["numerator"] / bucket["divisor"]
            if key[-1] == "Milliseconds":
                raw /= 1000
            if value is None or not math.isclose(value, raw, rel_tol=1e-12, abs_tol=1e-12):
                return difference("aggregation-total", value, raw, key=key, legacy=label)
    return None


def signature(diff):
    # Do not "minimize" to an unrelated bug. Slot/line/item or typed bucket
    # identifies the first divergent step; preserve its category as well.
    return tuple(json.dumps(diff.get(key), sort_keys=True) for key in
                 ("category", "phase", "slot", "item", "line", "key"))


def candidates(case):
    # Keep all execution inputs, alter one independent component at a time.
    for index, piece in enumerate(case["equipment"]):
        candidate = copy.deepcopy(case)
        del candidate["equipment"][index]
        yield candidate
        for field in ("cards", "enchants"):
            for position, item in enumerate(piece[field]):
                if item is not None:
                    candidate = copy.deepcopy(case)
                    candidate["equipment"][index][field][position] = None
                    yield candidate
        for field in ("refine", "grade"):
            if piece[field]:
                candidate = copy.deepcopy(case)
                candidate["equipment"][index][field] = 0
                yield candidate
    for skill, value in case["enabled_skills"].items():
        if value:
            candidate = copy.deepcopy(case)
            del candidate["enabled_skills"][skill]
            yield candidate
    for index in range(len(case["used_skills"])):
        candidate = copy.deepcopy(case)
        del candidate["used_skills"][index]
        yield candidate


def minimize(case, initial, evaluate, budget):
    current = case
    attempts = 0
    result = initial
    wanted = signature(initial["difference"])
    while attempts < budget:
        for candidate in candidates(current):
            if attempts >= budget:
                return current, result, attempts, False
            attempts += 1
            checked = evaluate(candidate)
            if checked["difference"] and signature(checked["difference"]) == wanted:
                current, result = candidate, checked
                break
        else:
            return current, result, attempts, True
    return current, result, attempts, False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frozen", type=Path)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=69906)
    parser.add_argument("--cases", type=int, default=128)
    parser.add_argument("--shrink-budget", type=int, default=128)
    parser.add_argument("--replay", type=Path)
    parser.add_argument("--corpus", type=Path, help="verified fixed Python corpus; regressions remain live")
    parser.add_argument("--all-sets", action="store_true")
    parser.add_argument("--out", type=Path, default=HERE / "target" / "fuzz")
    args = parser.parse_args()
    if not 0 <= args.cases <= 10000 or not 0 <= args.shrink_budget <= 1000:
        parser.error("case/shrink counts outside bounded range")
    if args.corpus and (args.replay or args.all_sets or args.cases != 0):
        parser.error('--corpus requires --cases 0 and cannot be combined with --replay/--all-sets')
    frozen = args.frozen.resolve()
    head = subprocess.check_output(["git", "-C", str(frozen), "rev-parse", "HEAD"],
                                   text=True).strip()
    if head != BASELINE:
        raise ValueError(f"expected frozen {BASELINE}, got {head}")
    oracle = Oracle(frozen)
    probe = Probe(args.probe.resolve())

    def evaluate(case, expected=None):
        if expected is None:
            expected = oracle.run(case)
        else:
            # JSON object keys are strings; the live oracle uses integer skill IDs.
            expected = {**expected, 'enabled_skills': {int(k): v for k, v in expected['enabled_skills'].items()}}
        actual = probe.run(case)
        deviations = []
        return {"difference": compare(oracle, expected, actual, deviations),
                "known_deviations": deviations, "python": expected, "rust": actual}

    checked = 0
    combos = 0
    deviations = []
    eligible_sets = None
    try:
        if args.replay:
            saved = json.loads(args.replay.read_text(encoding="utf-8"))
            cases = [saved.get("case", saved)]
        else:
            regression = sorted((HERE / "fixtures" / "fuzz_regressions").glob("*.json"))
            cases = [json.loads(path.read_text(encoding="utf-8")) for path in regression]
            if args.cases or args.all_sets:
                generator = Generator(oracle)
                rng = random.Random(args.seed)
                set_order = sorted(generator.combos)
                eligible_sets = len(set_order)
                write_json(args.out / "eligible_sets.json", {
                    "baseline": BASELINE, "slots": list(SLOTS), "eligible_sets": eligible_sets,
                    "sets": [{"combo": combo, "placements": [
                        {"job_id": job, "gear": gear, "cards": cards}
                        for job, gear, cards in generator.combos[combo]]} for combo in set_order]})
                rng.shuffle(set_order)
                targets = set_order if args.all_sets else set_order[: (args.cases + 1) // 2]
                cases.extend(generator.case(args.seed, index, rng, combo)
                             for index, combo in enumerate(targets))
                random_count = args.cases if args.all_sets else args.cases - len(targets)
                cases.extend(generator.case(args.seed, len(targets) + index, rng)
                             for index in range(random_count))
        pairs = ((case, None) for case in cases)
        corpus_manifest = None
        if args.corpus:
            from loadout_cache import ELIGIBLE, IDENTITY, read_rows, validate
            corpus_manifest = validate(args.corpus, json.loads(IDENTITY.read_bytes()))
            eligible_sets = corpus_manifest["counts"]["eligible_sets"]
            write_json(args.out / "oracle_corpus_manifest.json", corpus_manifest)
            write_json(args.out / "eligible_sets.json", json.loads((args.corpus / ELIGIBLE).read_bytes()))
            pairs = chain(pairs, ((row["case"], row["python"]) for row in read_rows(args.corpus)))
        seeds = args.seed if corpus_manifest is None else corpus_manifest["identity"]["corpus"]["seeds"]
        for case, cached_expected in pairs:
            if case["schema"] != "ro-equipment-fuzz-v1" or case["baseline"] != BASELINE:
                raise ValueError("invalid replay schema/baseline")
            checked += 1
            combos += int(case.get("targeted_combo") is not None)
            write_json(args.out / "inflight.json", case)
            result = evaluate(case, cached_expected)
            if result["known_deviations"]:
                deviations.append({"case": {"seed": case["seed"], "index": case["index"],
                                            "equipment": case["equipment"], "job_id": case["job_id"]},
                                   "differences": result["known_deviations"]})
                write_json(args.out / "known_deviations.json", deviations)
            if result["difference"]:
                # Save the exact failing build *before* any shrink attempt.
                write_json(args.out / "failure.json", {"case": case, **result})
                if cached_expected is not None:
                    # A cached failing oracle must itself be reproducible.
                    fresh = evaluate(case)
                    if json.dumps(fresh["python"], sort_keys=True) != json.dumps(result["python"], sort_keys=True):
                        write_json(args.out / "oracle_replay_mismatch.json", {
                            "case": case, "cached": result["python"], "fresh": fresh["python"]})
                        raise ValueError("cached Python snapshot differs from live frozen oracle")
                reduced, proof, attempts, complete = minimize(case, result, evaluate, args.shrink_budget)
                if reduced != case:
                    reduced = {**reduced, "original_targeted_combo": reduced.get("targeted_combo"),
                               "targeted_combo": None}
                write_json(args.out / "minimized.json", {"case": reduced, **proof,
                           "shrink_attempts": attempts, "one_minimal": complete})
                write_json(args.out / "regression_candidate.json", reduced)
                write_json(args.out / "summary.json", {"seed": seeds, "checked": checked,
                           "targeted_sets": combos, "eligible_sets": eligible_sets,
                           "known_deviation_cases": len(deviations), "difference": result["difference"],
                           "shrink_attempts": attempts, "one_minimal": complete})
                print("Loadout difference:", json.dumps(result["difference"], ensure_ascii=True), flush=True)
                print("Minimized case:", json.dumps(reduced, ensure_ascii=True), flush=True)
                return 1
        (args.out / "inflight.json").unlink(missing_ok=True)
        write_json(args.out / "summary.json", {"seed": seeds, "checked": checked,
                   "targeted_sets": combos, "eligible_sets": eligible_sets,
                   "known_deviation_cases": len(deviations), "differences": 0})
        print(f"Verified {checked} loadouts; {combos} targeted sets; {len(deviations)} reviewed-deviation cases; seed={seeds}", flush=True)
        return 0
    finally:
        probe.close()


if __name__ == "__main__":
    raise SystemExit(main())
