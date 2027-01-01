#!/usr/bin/env python3
"""Alternate fresh native processes, compare readiness/diagnostics and wall time."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


def summarize(samples):
    samples = sorted(samples)
    return {"p50": round(statistics.median(samples), 3),
            "p95": round(samples[math.ceil(len(samples) * .95) - 1], 3)}


def trial(executable, data, overlay):
    # No GUI, external API or persistent overlay. Redirect stdout to a temporary
    # file so wait4 can obtain the individual child's peak RSS on Linux.
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.perf_counter()
        p = subprocess.Popen([str(executable), str(data), str(overlay)],
                             stdout=out, stderr=err)
        peak = None
        if sys.platform.startswith("linux"):
            _, status, usage = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status)
            peak = usage.ru_maxrss
        else:
            p.wait()
        wall_ms = (time.perf_counter() - start) * 1000
        if p.returncode:
            err.seek(0)
            raise RuntimeError(err.read().decode(errors="replace"))
        out.seek(0)
        result = json.load(out)
        elapsed = result.pop("elapsed_ms")
        digest = hashlib.sha256(json.dumps(result, sort_keys=True,
                                           separators=(",", ":")).encode()).hexdigest()
        return {"native_ms": elapsed, "wall_ms": wall_ms, "peak_rss_kib": peak,
                "readiness_sha256": digest}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--reference", type=Path, help="optional original baseline executable")
    parser.add_argument("--data", type=Path, default=Path(__file__).resolve().parents[3] / "data")
    parser.add_argument("--rounds", type=int, default=7)
    args = parser.parse_args()
    if not 2 <= args.rounds <= 100:
        parser.error("rounds must be 2–100")
    exe = {"before": args.before.resolve(), "after": args.after.resolve()}
    if args.reference is not None:
        exe = {"reference": args.reference.resolve(), **exe}
    order = list(exe)
    results = {key: [] for key in exe}
    with tempfile.TemporaryDirectory(prefix="ro-startup-probe-") as temp:
        for i in range(args.rounds):
            offset = i % len(order)
            for key in order[offset:] + order[:offset]:
                results[key].append(trial(exe[key], args.data.resolve(),
                                          Path(temp) / f"{i}-{key}.json"))
    hashes = {row["readiness_sha256"] for rows in results.values() for row in rows}
    report = {"rounds_per_build": args.rounds, "identical_readiness": len(hashes) == 1}
    for key, rows in results.items():
        report[key] = {metric: summarize([r[metric] for r in rows])
                       for metric in ("native_ms", "wall_ms", "peak_rss_kib")
                       if rows[0][metric] is not None}
    print(json.dumps(report, indent=2))
    if len(hashes) != 1:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
