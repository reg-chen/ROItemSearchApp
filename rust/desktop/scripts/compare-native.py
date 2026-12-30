#!/usr/bin/env python3
"""Compare two release ui_parity_harness executables, without GUI or network.

Exact search/projection JSON comparison; only opaque project session IDs are
excluded when comparing the open response. Use the same raw data generation.
The anonymized fixtures are copied to separate temporary folders.
"""
import argparse
import itertools
import json
import math
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time


def call(process, command, args=None):
    start = time.perf_counter()
    process.stdin.write(json.dumps({"command": command, "args": args or {}}) + "\n")
    process.stdin.flush()
    line = process.stdout.readline()
    if not line:
        raise RuntimeError(f"{command}: harness closed unexpectedly")
    return json.loads(line), (time.perf_counter() - start) * 1000


def summary(samples):
    samples = sorted(samples)
    return {"median_ms": round(statistics.median(samples), 3),
            "p95_ms": round(samples[math.ceil(len(samples) * .95) - 1], 3)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--samples", type=int, default=50)
    args = parser.parse_args()
    if not 1 <= args.samples <= 1000:
        parser.error("samples must be 1–1000")
    root = Path(__file__).resolve().parents[3]
    player = {"jobId": 4255, "baseLevel": 260}
    kinds = ["equipment", "card", "enchant", "attachment", "pet", "unknown"]
    contexts = [
        {}, {"slot": 3}, {"player": player}, {"player": player, "slot": 3},
        {"player": player, "slot": 3, "socket": 3},
        {"player": player, "slot": 3, "socket": 3, "hostId": "460020"},
    ]
    requests = [
        ("catalog_search", {"kind": kind, "allItems": True, "query": query, "limit": 100, **context})
        for kind, context, query in itertools.product(
            kinds, contexts, ["", "491123", "4058", "310853", "雪花"])
    ]
    # Compare the entire compact selection, not just its first 100 results.
    requests += [
        ("catalog_choices", {"kind": kind, "allItems": True, "query": "", **context})
        for kind, context in itertools.product(kinds, [contexts[i] for i in (0, 3, 4, 5)])
    ]
    requests += [
        ("catalog_choices", {"kind": kind, "allItems": False, "eligibleOnly": True,
                             "query": "", **contexts[5]})
        for kind in kinds[:4]
    ]
    processes, sources = [], []
    with tempfile.TemporaryDirectory(prefix="ro-compare-") as work:
        temp = Path(work)
        try:
            for n, exe in enumerate([args.before, args.after]):
                folder = temp / str(n)
                folder.mkdir()
                source = folder / "source.json"
                shutil.copyfile(root / "rust/fixtures/real_builds/case-001.json", source)
                sources.append(source)
                processes.append(subprocess.Popen(
                    [str(exe.resolve()), str(root / "data"), str(source),
                     str(folder / "output.json"), str(folder / "preset.json")],
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                    text=True, encoding="utf-8"))
            mismatches = []
            row_count = 0
            for command, request in requests:
                before, _ = call(processes[0], command, {"request": request})
                after, _ = call(processes[1], command, {"request": request})
                if before != after:
                    mismatches.append({"command": command, "request": request})
                row_count += len(before.get("ok", {}).get("rows", []))
            print(json.dumps({"search_requests": len(requests), "rows_compared": row_count,
                              "search_mismatches": mismatches}, ensure_ascii=False), flush=True)
            fixtures = sorted((root / "rust/fixtures/real_builds").glob("case-*.json"))
            open_mismatches, projection_mismatches = [], []
            completed, rejected, incomplete = 0, 0, 0
            for fixture in fixtures:
                responses, projections = [], []
                for process, source in zip(processes, sources):
                    shutil.copyfile(fixture, source)
                    response, _ = call(process, "project_open")
                    if "ok" in response:
                        session = response["ok"]
                        session_id = session.pop("id")
                        projection, _ = call(process, "character_stats",
                                             {"id": session_id, "draft": session["draft"]})
                        call(process, "project_close", {"id": session_id})
                    else:
                        projection = {"not_opened": True}
                    responses.append(response)
                    projections.append(projection)
                if responses[0] != responses[1]:
                    open_mismatches.append(fixture.name)
                if projections[0] != projections[1]:
                    projection_mismatches.append(fixture.name)
                if projections[0].get("ok", {}).get("complete"):
                    completed += 1
                elif "error" in projections[0] or projections[0].get("not_opened"):
                    rejected += 1
                else:
                    incomplete += 1
            print(json.dumps({"fixtures": len(fixtures), "complete": completed, "rejected": rejected,
                              "incomplete": incomplete, "open_mismatches": open_mismatches,
                              "projection_mismatches": projection_mismatches}), flush=True)
            workloads = {
                "blank": {"kind": "equipment", "allItems": True, "query": "", "limit": 100},
                "keyword": {"kind": "equipment", "allItems": True, "query": "雪花", "limit": 100},
                "full_context": {"kind": "equipment", "allItems": True, "query": "",
                                 "limit": 100, "slot": 10, "player": player},
                "attachment_browse": {"kind": "attachment", "allItems": True,
                                      "query": "", "limit": 100},
            }
            for label, query in workloads.items():
                timings = [[], []]
                for _ in range(5):
                    for process in processes:
                        call(process, "catalog_search", {"request": query})
                for i in range(args.samples):
                    for n in ([0, 1] if i % 2 == 0 else [1, 0]):
                        _, duration = call(processes[n], "catalog_search", {"request": query})
                        timings[n].append(duration)
                print(json.dumps({"workload": label, "before": summary(timings[0]),
                                  "after": summary(timings[1])}), flush=True)
            if mismatches or open_mismatches or projection_mismatches:
                raise SystemExit(1)
        finally:
            for process in processes:
                process.stdin.close()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                process.stdout.close()


if __name__ == "__main__":
    main()
