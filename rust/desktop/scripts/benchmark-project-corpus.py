#!/usr/bin/env python3
"""Run a fixed anonymous project corpus through one or two native release probes.

The second executable, if supplied, must produce the same complete DTOs.
Store per-scenario SHA-256, not large redundant projection payloads.
"""
import argparse
import collections
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import tempfile


def quantiles(values):
    values = sorted(values)
    return {"p50": round(statistics.median(values), 3),
            "p95": round(values[math.ceil(len(values) * .95) - 1], 3)}


def run(executable, data, corpus, work):
    timings = collections.defaultdict(list)
    hashes = {}
    counts = collections.Counter()
    sizes = []
    with corpus.open(encoding="utf-8") as source:
        process = subprocess.Popen(
            [str(executable.resolve()), "run", str(data.resolve()), str(work)],
            stdin=source, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        try:
            for line in process.stdout:
                row = json.loads(line)
                for key, value in row.pop("timing").items():
                    timings[key].append(value)
                counts["complete" if row["complete"] else "incomplete"] += 1
                sizes.append(row["bytes"])
                key = f'{row["case"]}/{row["target"]}'
                if key in hashes:
                    raise RuntimeError("duplicate corpus identity")
                hashes[key] = hashlib.sha256(json.dumps(
                    row, sort_keys=True, ensure_ascii=False, separators=(",", ":")
                ).encode()).hexdigest()
        finally:
            process.stdout.close()
            if process.wait():
                raise RuntimeError("native probe failed")
    if not hashes:
        raise RuntimeError("empty corpus")
    return {
        "count": len(hashes), "status": dict(counts),
        "payload_bytes": quantiles(sizes),
        "timing": {key: quantiles(value) for key, value in timings.items()},
        "hashes": hashes,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--after", type=Path)
    args = parser.parse_args()
    data = Path(__file__).resolve().parents[3] / "data"
    with tempfile.TemporaryDirectory(prefix="ro-json-perf-") as temp:
        root = Path(temp)
        results = {}
        for label, executable in (("before", args.before), ("after", args.after)):
            if executable is None:
                continue
            work = root / label
            work.mkdir()
            results[label] = run(executable, data, args.corpus, work)
        comparison = {"corpus_sha256": hashlib.sha256(args.corpus.read_bytes()).hexdigest()}
        if "after" in results:
            a, b = results["before"]["hashes"], results["after"]["hashes"]
            comparison["mismatches"] = sorted(k for k in a.keys() | b.keys() if a.get(k) != b.get(k))
        for label, result in results.items():
            comparison[label] = {k: v for k, v in result.items() if k != "hashes"}
        print(json.dumps(comparison, ensure_ascii=False, indent=2))
        if comparison.get("mismatches"):
            raise SystemExit(1)


if __name__ == "__main__":
    main()
