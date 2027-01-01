#!/usr/bin/env python3
"""Compare two native replay probes against user-supplied RRF files.

Full decoded and projected contents remain in process memory; output is
aggregate counts, timings and differing field names only. Never store
original recordings or the raw executable output in the repository.
"""
import argparse
import collections
import json
from pathlib import Path
import statistics
import subprocess
import tempfile


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def run(executable, data, paths, work):
    raw = subprocess.check_output([
        str(executable.resolve()), str(data.resolve()), str(work / "unused-overlay.json"),
        *(str(x.resolve()) for x in paths)
    ])
    return json.loads(raw)


def summarize(value):
    samples = collections.defaultdict(list)
    packets = pages = complete = 0
    for case in value["cases"]:
        for field, times in case["timings"].items():
            samples[field].extend(times)
        output = case["output"]
        packets += len(output["snapshot"]["packets"])
        pages += sum(len(tab["pages"]) for tab in output["views"])
        complete += bool(output["post_review"].get("ok", {}).get("complete"))
    return {
        "cases": len(value["cases"]), "packets": packets, "view_pages": pages,
        "complete_after_simulated_review": complete,
        "startup_median_ms": {k: round(statistics.median(v), 3) for k, v in value["startup"].items()},
        "stage_median_ms": {k: round(statistics.median(v), 3) for k, v in samples.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("rrf", type=Path, nargs="+")
    args = parser.parse_args()
    data = Path(__file__).resolve().parents[3] / "data"
    with tempfile.TemporaryDirectory(prefix="ro-rrf-compare-") as temp:
        work = Path(temp)
        variants = [run(exe, data, args.rrf, work) for exe in (args.before, args.after)]
    before, after = variants
    mismatches = []
    for i, (a, b) in enumerate(zip(before["cases"], after["cases"])):
        if a["file"] != b["file"]:
            mismatches.append({"case": i, "fields": ["file identity"]})
        elif canonical(a["output"]) != canonical(b["output"]):
            fields = a["output"].keys() | b["output"].keys()
            mismatches.append({
                "case": i,
                "fields": sorted(k for k in fields
                                 if k not in a["output"] or k not in b["output"]
                                 or canonical(a["output"][k]) != canonical(b["output"][k])),
            })
    if len(before["cases"]) != len(after["cases"]):
        mismatches.append({"fields": ["case count"]})
    print(json.dumps({"before": summarize(before), "after": summarize(after),
                      "mismatches": mismatches}, ensure_ascii=False, indent=2))
    if mismatches:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
