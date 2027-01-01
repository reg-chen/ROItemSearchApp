"""Optional Core-only audit of a saved legal loadout corpus.

Each build gets deterministic legal learned skills and nonexclusive buffs;
all builds use the same ten complete monster snapshots. This is an invariant
and completeness check, not a Python damage oracle. The input corpus can be
the existing fixed loadout cache or a separately generated fresh gzip corpus.
No Python calculation is repeated here.
"""
import argparse
from collections import Counter, defaultdict
import gzip
import json
from pathlib import Path
import subprocess
import time

FROZEN = "699d06cb35eac5f1b1651f56493b8877d01a3273"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path, help="JSONL or gzipped JSONL containing case records")
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--sample-enchants", action="store_true", help="sample source-proven free socket routes, prioritize unseen enchant IDs")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    opener = gzip.open if args.corpus.suffix == ".gz" else open
    counters = Counter()
    jobs, skills, buffs, enchants = set(), set(), set(), set()
    stages = defaultdict(lambda: [0, 0, 0, 0, 0])
    formulas = defaultdict(set)
    targets, rejections, errors = Counter(), Counter(), Counter()
    started = time.monotonic()

    def summary():
        return {
            **counters,
            "jobs_seen": len(jobs),
            "learned_skill_ids_seen": len(skills),
            "buff_ids_selected": len(buffs),
            "enchant_ids_selected": sorted(enchants),
            "stage_counts": dict(stages),  # visited, math-changed, rounded-changed, scenarios visited/changed
            "formula_ids": {key: sorted(ids) for key, ids in formulas.items()},
            "target_complete_counts": dict(targets),
            "character_rejections": dict(rejections),
            "scenario_errors": dict(errors),
            "seconds": round(time.monotonic() - started, 2),
        }

    with opener(args.corpus, "rt", encoding="utf-8") as source, (
        args.out / "targets.log"
    ).open("w", encoding="utf-8") as log, (
        args.out / "scenarios.jsonl"
    ).open("w", encoding="utf-8") as output:
        process = subprocess.Popen(
            [str(args.probe.resolve())] + (["--sample-enchants"] if args.sample_enchants else []), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=log, encoding="utf-8", text=True, bufsize=1,
        )
        try:
            for line in source:
                case = json.loads(line)["case"]
                if case.get("schema") != "ro-equipment-fuzz-v1" or case.get("baseline") != FROZEN:
                    raise ValueError("invalid loadout schema or frozen source identity")
                process.stdin.write(json.dumps(case, ensure_ascii=True) + "\n")
                process.stdin.flush()
                result_line = process.stdout.readline()
                if not result_line:
                    raise RuntimeError(f"scenario probe unexpectedly stopped: {process.poll()}")
                result = json.loads(result_line)
                output.write(result_line)
                counters["checked"] += 1
                jobs.add(result["job"])
                skills.update(result["learned"])
                if "skipped" in result:
                    counters["skipped_no_damage_skill"] += 1
                elif "rejected" in result:
                    counters["rejected_by_strict_character"] += 1
                    rejections[result["rejected"].split(" {")[0].split("(")[0]] += 1
                else:
                    rows = result["results"]
                    if len(rows) != 10:
                        raise ValueError("expected all ten fixed targets")
                    counters["accepted_full_10"] += 1
                    buffs.update(result["buffs"])
                    enchants.update(result.get("sampled_enchants", []))
                    for row in rows:
                        counters["results_checked"] += 1
                        if "error" in row:
                            counters["errors"] += 1
                            errors[row["error"].split(" {")[0].split("(")[0]] += 1
                        else:
                            counters["complete_combat_results"] += 1
                            targets[row["target"]] += 1
                            counters["isolation_ok"] += int(row["single_multi_isolation"])
                            counters["defense_ok"] += int(row["defense_ok"])
                            counters["buff_effect_changed"] += int(row["buff_changes_effects_or_status"])
                            counters["optional_timing_gaps"] += row["optional_timing_unavailable"]
                            for stage, counts in row["stage_coverage"].items():
                                total = stages[stage]
                                for i in range(3):
                                    total[i] += counts[i]
                                total[3] += 1
                                total[4] += int(counts[2] > 0)
                            for id_, source in row["formula_coverage"]:
                                formulas[source].add(id_)
                if counters["checked"] % 100 == 0:
                    print(json.dumps(dict(counters)), flush=True)
                    output.flush()
        finally:
            process.stdin.close()
            if process.wait(timeout=120):
                raise RuntimeError("scenario probe failed")
    result = summary()
    for line in (args.out / "targets.log").read_text(encoding="utf-8").splitlines():
        for prefix, field in [("COVERAGE_CATALOG ", "catalog"), ("ENCHANT_COVERAGE ", "enchant_coverage")]:
            if line.startswith(prefix):
                result[field] = json.loads(line[len(prefix):])
    (args.out / "summary.json").write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(dict(counters), ensure_ascii=False))
    return int(
        not counters["checked"]
        or counters["accepted_full_10"] != counters["checked"]
        or counters["results_checked"] != counters["complete_combat_results"]
        or counters["isolation_ok"] != counters["complete_combat_results"]
        or counters["defense_ok"] != counters["complete_combat_results"]
    )


if __name__ == "__main__":
    raise SystemExit(main())
