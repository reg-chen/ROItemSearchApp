#!/usr/bin/env python3
"""Measure the native release harness without a Windows WebView or external API.

Build: cargo build --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --example ui_parity_harness
Pass the resulting executable's actual path. Uses anonymized case-001 and a
temporary output directory; does not write the fixture or modify game data.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time


def summarize(samples):
    ordered = sorted(samples)
    return {
        "n": len(samples),
        "median_ms": round(statistics.median(samples), 3),
        "p95_ms": round(ordered[math.ceil(len(samples) * 0.95) - 1], 3),
        "min_ms": round(ordered[0], 3),
        "max_ms": round(ordered[-1], 3),
    }


def memory(process):
    """Linux process RSS/peak only, not a Windows desktop memory estimate."""
    try:
        return {
            line.split(":", 1)[0]: line.split(":", 1)[1].strip()
            for line in Path(f"/proc/{process.pid}/status").read_text().splitlines()
            if line.startswith(("VmRSS:", "VmHWM:"))
        }
    except OSError:
        return {}


def call(process, command, args=None):
    start = time.perf_counter()
    process.stdin.write(json.dumps({"command": command, "args": args or {}}) + "\n")
    process.stdin.flush()
    line = process.stdout.readline()
    elapsed = (time.perf_counter() - start) * 1000
    if not line:
        raise RuntimeError(f"{command}: harness closed unexpectedly")
    response = json.loads(line)
    if "error" in response:
        raise RuntimeError(f"{command}: {response['error']}")
    return response["ok"], elapsed, len(line.encode("utf-8"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("harness", type=Path)
    parser.add_argument("--samples", type=int, default=30)
    parser.add_argument("--starts", type=int, default=3)
    args = parser.parse_args()
    if not (1 <= args.samples <= 1000 and 1 <= args.starts <= 20):
        parser.error("samples must be 1–1000, starts 1–20")
    root = Path(__file__).resolve().parents[3]
    result = {}
    with tempfile.TemporaryDirectory(prefix="ro-perf-") as tmp:
        work = Path(tmp)
        source = work / "source.json"
        shutil.copyfile(root / "rust/fixtures/real_builds/case-001.json", source)
        start_times = []
        for i in range(args.starts):
            with (work / "harness.log").open("w", encoding="utf-8") as log:
                start = time.perf_counter()
                process = subprocess.Popen(
                    [str(args.harness.resolve()), str(root / "data"), str(source),
                     str(work / "output.json"), str(work / "preset.json")],
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log,
                    text=True, encoding="utf-8",
                )
                try:
                    call(process, "host_status")
                    start_times.append((time.perf_counter() - start) * 1000)
                    if i + 1 != args.starts:
                        continue
                    result["startup"] = summarize(start_times)
                    result["startup_memory"] = memory(process)
                    session, duration, _ = call(process, "project_open")
                    result["open_project_ms"] = round(duration, 3)
                    project = {"id": session["id"], "draft": session["draft"]}
                    projection, duration, size = call(process, "character_stats", project)
                    if not projection["complete"]:
                        raise RuntimeError("case-001 must reach the complete calculation stage")
                    result["first_calculation"] = {
                        "ms": round(duration, 3), "response_bytes": size,
                    }
                    result["projection_sections_bytes"] = {
                        key: len(json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode())
                        for key, value in projection.items()
                    }
                    workloads = [
                        ("character_stats", "character_stats", project),
                        ("browse_all", "catalog_search",
                         {"request": {"kind": "equipment", "allItems": True, "query": "", "limit": 100}}),
                        ("search_snowflower", "catalog_search",
                         {"request": {"kind": "equipment", "allItems": True, "query": "雪花", "limit": 100}}),
                        ("equipment_choices", "catalog_choices", {"request": {
                            "kind": "equipment", "allItems": False, "eligibleOnly": True,
                            "query": "", "slot": 10, "player": {
                                "jobId": session["draft"]["jobId"], "baseLevel": session["draft"]["baseLevel"],
                            },
                        }}),
                    ]
                    for label, command, payload in workloads:
                        times = []
                        fingerprints = set()
                        for _ in range(args.samples):
                            value, duration, size = call(process, command, payload)
                            times.append(duration)
                            fingerprints.add(hashlib.sha256(json.dumps(
                                value, sort_keys=True, ensure_ascii=False).encode()).hexdigest())
                        if len(fingerprints) != 1:
                            raise RuntimeError(f"{label}: non-deterministic output")
                        result[label] = {
                            **summarize(times), "response_bytes": size,
                            "total": value.get("total"), "sha256": fingerprints.pop(),
                            "memory": memory(process),
                        }
                finally:
                    process.stdin.close()
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()
                    process.stdout.close()
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
