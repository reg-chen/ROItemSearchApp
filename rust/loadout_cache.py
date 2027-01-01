"""Cache only the legal generated builds and frozen Python raw snapshots.

The comparison, reviewed ingress checks, and any failure shrink run against
the current Rust executable every time. Regression fixtures always execute
live. No pass/fail state is saved in this cache.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import shutil
import tempfile

from evaluation_cache import (
    BASELINE, HERE, build_identity, canonical, digest_bytes, file_record,
    hash_files, load_json, local_dependencies, output, require, require_file,
    verify_dependencies,
)

SCHEMA = "ro-frozen-loadout-corpus-v1"
CACHE = HERE / "target" / "oracle-loadouts"
IDENTITY = HERE / "target" / "loadout-identity.json"
CORPUS = "corpus.jsonl"
ELIGIBLE = "eligible_sets.json"
MANIFEST = "manifest.json"
SEEDS = (52104792796, 52133229594)  # original failure and verified later run
CASES = 128
ELIGIBLE_SETS = 2491  # frozen legal-placement census


def build_corpus_identity(frozen):
    identity = build_identity(frozen)
    sources = local_dependencies(HERE, ("equipment_fuzz.py", "loadout_cache.py"))
    sources.extend(("evaluation-oracle-requirements.lock", "fixtures/legacy_key_collisions.json"))
    identity.update(schema=SCHEMA, generators=hash_files(HERE, sources),
                    corpus={"seeds": list(SEEDS), "cases_per_seed": CASES,
                            "eligible_sets": ELIGIBLE_SETS})
    return identity


def corpus_key(identity):
    return SCHEMA + "-" + digest_bytes(canonical(identity))


def read_rows(directory):
    require_file(directory / CORPUS)
    with (directory / CORPUS).open("rb") as stream:
        for line in stream:
            yield json.loads(line)


def inspect(directory, identity):
    require_file(directory / ELIGIBLE)
    eligible = load_json(directory / ELIGIBLE)
    require(eligible["baseline"] == BASELINE and isinstance(eligible["sets"], list),
            "eligible-set format")
    require(eligible["eligible_sets"] == len(eligible["sets"]) == identity["corpus"]["eligible_sets"],
            "eligible-set count changed")
    valid_sets = {row["combo"] for row in eligible["sets"]}
    require(len(valid_sets) == eligible["eligible_sets"], "duplicate eligible set")
    seeds = identity["corpus"]["seeds"]
    cases = identity["corpus"]["cases_per_seed"]
    require(len(seeds) == len(set(seeds)) and cases > 0, "invalid corpus identity")
    target_count = min((cases + 1) // 2, len(valid_sets))
    counts = Counter()
    targets = {seed: set() for seed in seeds}
    steps = 0
    for ordinal, row in enumerate(read_rows(directory)):
        require(ordinal < len(seeds) * cases and set(row) == {"case", "python"}, "corpus row format/count")
        case, snapshot = row["case"], row["python"]
        seed, index = seeds[ordinal // cases], ordinal % cases
        require(case["schema"] == "ro-equipment-fuzz-v1" and case["baseline"] == BASELINE
                and case["seed"] == seed and case["index"] == index, "corpus case identity/order")
        require(type(case["job_id"]) is int and isinstance(case["equipment"], list)
                and bool(case["equipment"]) and isinstance(case["variables"], dict)
                and isinstance(case["get_values"], dict) and isinstance(case["enabled_skills"], dict)
                and isinstance(case["used_skills"], list) and isinstance(case["pure_jobs"], list)
                and case["get_values"].get("19") == case["job_id"], "case input format")
        gear = case["equipment"]
        require(len(gear) == len({piece["slot"] for piece in gear}), "duplicate equipment slot")
        ordinary = []
        for piece in gear:
            require(type(piece["slot"]) is int and type(piece["item"]) is int
                    and type(piece["refine"]) is int and type(piece["grade"]) is int
                    and isinstance(piece["cards"], list) and isinstance(piece["enchants"], list),
                    "equipment input format")
            ordinary.extend((piece["slot"], item, False)
                            for item in [piece["item"], *piece["cards"], *piece["enchants"]] if item)
        target = case["targeted_combo"]
        if index < target_count:
            require(target in valid_sets and target not in targets[seed], "targeted-set census")
            targets[seed].add(target)
        else:
            require(target is None, "unexpected targeted case")
        require(set(snapshot) == {"prepass", "effects", "enabled_skills", "used_skills"}
                and isinstance(snapshot["enabled_skills"], dict)
                and isinstance(snapshot["used_skills"], list), "Python snapshot format")
        for phase in ("prepass", "effects"):
            programs = snapshot[phase]
            require(isinstance(programs, list), "program list format")
            identities = [(program["slot"], program["item"], program["combo"]) for program in programs]
            if phase == "prepass":
                require(identities == list(dict.fromkeys(ordinary)), "snapshot prepass census")
            else:
                require(identities[:len(ordinary)] == ordinary
                        and all(combo is True for _, _, combo in identities[len(ordinary):]),
                        "snapshot effects census")
                if target is not None:
                    require(any(item == target and combo for _, item, combo in identities),
                            "targeted set missing from snapshot")
            for program in programs:
                require(set(program) == {"slot", "item", "combo", "steps", "lines"}
                        and isinstance(program["steps"], list) and isinstance(program["lines"], list),
                        "program trace format")
                last = 0
                for step in program["steps"]:
                    require(type(step["line"]) is int and step["line"] > last
                            and step["kind"] in {"condition", "assignment", "call"}
                            and "value" in step, "trace step order/format")
                    if step["kind"] == "call":
                        require(set(step) == {"line", "kind", "opcode", "value", "output", "state", "scalars"}
                                and isinstance(step["opcode"], str)
                                and all(isinstance(step[k], list) for k in ("value", "output", "state", "scalars")),
                                "call trace format")
                    else:
                        require(set(step) == {"line", "kind", "value"}, "non-call trace format")
                    last = step["line"]
                    steps += 1
        counts[seed] += 1
    require(dict(counts) == dict.fromkeys(seeds, cases), "corpus case count")
    require(all(len(values) == target_count for values in targets.values()), "targeted set count")
    return {
        "files": {name: file_record(directory / name) for name in (CORPUS, ELIGIBLE)},
        "counts": {"cases": sum(counts.values()), "trace_steps": steps,
                   "targeted_sets": sum(map(len, targets.values())), "eligible_sets": len(valid_sets),
                   "per_seed": {str(seed): counts[seed] for seed in seeds}},
    }


def manifest_for(directory, identity):
    return {"schema": SCHEMA, "key": corpus_key(identity), "identity": identity,
            **inspect(directory, identity)}


def validate(directory, identity):
    require_file(directory / MANIFEST)
    require({p.name for p in directory.iterdir()} == {CORPUS, ELIGIBLE, MANIFEST},
            "unexpected cached files")
    manifest = load_json(directory / MANIFEST)
    require(manifest.get("schema") == SCHEMA and manifest.get("key") == corpus_key(identity)
            and manifest.get("identity") == identity, "loadout cache identity mismatch")
    require(manifest == manifest_for(directory, identity), "loadout cache manifest/integrity mismatch")
    return manifest


def status(manifest, mode):
    print(f"Loadout corpus {mode}: {manifest['counts']['cases']} cases, "
          f"{manifest['counts']['targeted_sets']} targeted sets, "
          f"{manifest['counts']['trace_steps']} trace steps; "
          f"SHA-256 {manifest['files'][CORPUS]['sha256']}")


def write_corpus(directory, identity, oracle, generator):
    from equipment_fuzz import SLOTS
    import random

    set_order = sorted(generator.combos)
    directory.mkdir(parents=True, exist_ok=True)
    (directory / ELIGIBLE).write_bytes(canonical({
        "baseline": BASELINE, "slots": list(SLOTS), "eligible_sets": len(set_order),
        "sets": [{"combo": combo, "placements": [{"job_id": job, "gear": gear, "cards": cards}
                   for job, gear, cards in generator.combos[combo]]} for combo in set_order],
    }) + b"\n")
    count = identity["corpus"]["cases_per_seed"]
    with (directory / CORPUS).open("wb") as stream:
        for seed in identity["corpus"]["seeds"]:
            rng = random.Random(seed)
            targets = list(set_order)
            rng.shuffle(targets)
            targets = targets[:(count + 1) // 2]
            for index in range(count):
                case = generator.case(seed, index, rng, targets[index] if index < len(targets) else None)
                # Serialize actual raw oracle snapshots, not projected values
                # or any comparison with Rust.
                stream.write(canonical({"case": case, "python": oracle.run(case)}) + b"\n")
    manifest = manifest_for(directory, identity)
    (directory / MANIFEST).write_bytes(canonical(manifest))
    return manifest


def generate(frozen, identity):
    # Lazy import lets equipment_fuzz consume this module without cycling.
    from equipment_fuzz import Generator, Oracle

    require(verify_dependencies() == identity["dependencies"], "loadout dependency mismatch")
    oracle = Oracle(frozen)
    generator = Generator(oracle)
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE.parent) as temp:
        staging = Path(temp) / "corpus"
        manifest = write_corpus(staging, identity, oracle, generator)
        if CACHE.exists():
            shutil.rmtree(CACHE)
        staging.replace(CACHE)
    status(manifest, "generated")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("identity", "restore", "generate", "verify-deps"))
    parser.add_argument("--frozen", type=Path)
    parser.add_argument("--cache-hit", default="")
    args = parser.parse_args()
    if args.command == "identity":
        identity = build_corpus_identity(args.frozen)
        IDENTITY.parent.mkdir(parents=True, exist_ok=True)
        IDENTITY.write_bytes(canonical(identity))
        output("key", corpus_key(identity))
    elif args.command == "restore":
        identity = load_json(IDENTITY)
        valid = False
        if args.cache_hit == "true":
            try:
                status(validate(CACHE, identity), "hit")
                valid = True
            except (ValueError, KeyError, TypeError, OSError, AttributeError, IndexError) as error:
                print(f"::warning::Invalid exact loadout cache; regenerate: {error}")
        else:
            print("Loadout oracle cache miss (no exact match)")
        if not valid and CACHE.exists():
            shutil.rmtree(CACHE)
        output("valid", str(valid).lower())
    elif args.command == "verify-deps":
        require(verify_dependencies() == load_json(IDENTITY)["dependencies"], "loadout dependency mismatch")
    else:
        identity = load_json(IDENTITY)
        require(identity == build_corpus_identity(args.frozen), "loadout identity changed before generation")
        generate(args.frozen.resolve(), identity)


if __name__ == "__main__":
    main()
