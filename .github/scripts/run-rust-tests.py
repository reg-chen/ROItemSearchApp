#!/usr/bin/env python3
"""Compile Rust tests once, then run independent libtest binaries concurrently.

One process per binary preserves process-local test fixtures. Each process uses
one test thread so the total CPU budget is bounded by --workers. Cargo still
runs doctests separately. Never runs ignored tests or skips a failed binary.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def compile_tests(manifest):
    command = ["cargo", "test", "--locked", "--manifest-path", str(manifest),
               "--no-run", "--message-format=json"]
    binaries = {}
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True,
                          encoding="utf-8", errors="replace") as cargo:
        assert cargo.stdout is not None
        for line in cargo.stdout:
            message = json.loads(line)
            if message.get("reason") == "compiler-message":
                print(message["message"].get("rendered") or "", end="", file=sys.stderr)
            if (message.get("reason") == "compiler-artifact"
                    and message.get("profile", {}).get("test")
                    and message.get("executable")):
                executable = Path(message["executable"])
                binaries[executable] = (message["target"]["name"],
                                        Path(message["manifest_path"]).parent)
        status = cargo.wait()
    if status != 0:
        raise SystemExit(status)
    if not binaries:
        raise RuntimeError("Cargo returned no test executables")
    return [(name, path, cwd) for path, (name, cwd) in binaries.items()]


def execute(binary):
    name, path, cwd = binary
    start = time.monotonic()
    proc = subprocess.run([str(path), "--test-threads=1"], cwd=cwd,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, encoding="utf-8", errors="replace")
    return name, proc.returncode, time.monotonic() - start, proc.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--workers", type=int, default=min(4, os.cpu_count() or 1))
    args = parser.parse_args()
    if not 1 <= args.workers <= 4:
        parser.error("--workers must be 1–4")
    manifest = args.manifest.resolve()
    binaries = compile_tests(manifest)
    start = time.monotonic()
    print(f"Running {len(binaries)} test binaries with {args.workers} workers", flush=True)
    failed = False
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        for name, code, seconds, output in pool.map(execute, binaries):
            print(f"=== {name}: {seconds:.2f}s (exit {code}) ===", flush=True)
            print(output, end="", flush=True)
            failed |= code != 0
    print(f"Test binary wall time: {time.monotonic() - start:.2f}s", flush=True)
    # Preserve the default cargo test contract, including doctests.
    docs = subprocess.run(["cargo", "test", "--locked", "--manifest-path",
                           str(manifest), "--doc"])
    raise SystemExit(1 if failed or docs.returncode else 0)


if __name__ == "__main__":
    main()
