"""Exact-key, integrity-checked cache for frozen Python evaluation inputs.

This does NOT run Rust, cache test results, or change the frozen oracle.
Cache only the three Python exports and a manifest. Every CI invocation copies
verified bytes to the ordinary reference directory before the complete test.
"""
import argparse
import ast
from collections import Counter
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
REFERENCE = HERE / "target" / "reference"
CACHE = HERE / "target" / "oracle-evaluation"
IDENTITY = HERE / "target" / "evaluation-identity.json"
LOCK = HERE / "evaluation-oracle-requirements.lock"
SCHEMA = "ro-frozen-evaluation-oracle-v1"
BASELINE = "699d06cb35eac5f1b1651f56493b8877d01a3273"
FILES = ("evaluation_profiles.json", "evaluation_trace.jsonl", "evaluation_search.json")
MANIFEST = "manifest.json"
BASE_PROFILES = {"zero", "mid", "expanded", "high"}
# Frozen coverage observed in run 52104792796. Any intentional change to the
# corpus/search budget needs its own reviewed coverage-contract change.
COVERAGE = {
    "base_contexts": 57096, "targeted_contexts": 64247, "all_calls": 72048,
    "base_covered": 67865, "remaining": 370, "max_per_script": 512,
    "max_total": 150000,
    "terminations": {"covered": 1071, "domain_exhausted": 18,
                     "per_script_limit": 69, "global_limit": 0},
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=True,
                      separators=(",", ":"), allow_nan=False).encode("utf-8")


def digest_bytes(data):
    return hashlib.sha256(data).hexdigest()


def digest_file(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def hash_files(root, paths):
    rows = {}
    for relative in sorted(set(paths)):
        path = root / relative
        require(path.is_file(), f"missing input: {relative}")
        rows[relative] = digest_file(path)
    return rows


def local_dependencies(root, entrypoints):
    """Transitive static local imports. Frozen imports are fingerprinted by git
    checkout separately; stdlib and external imports by Python/lock/platform.
    """
    pending = list(entrypoints)
    found = set()
    while pending:
        path = pending.pop()
        if path in found:
            continue
        found.add(path)
        tree = ast.parse((root / path).read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                names = [alias.name for alias in node.names]
            elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
                names = [node.module] + [node.module + "." + alias.name for alias in node.names]
            else:
                continue
            for name in names:
                # Include package initializers and module source, when local.
                parts = name.split(".")
                for size in range(1, len(parts) + 1):
                    module = "/".join(parts[:size])
                    for relative in (module + ".py", module + "/__init__.py"):
                        if (root / relative).is_file() and relative not in found:
                            pending.append(relative)
    return sorted(found)


def normalize_name(name):
    return re.sub(r"[-_.]+", "-", name).lower()


def locked_dependencies(path=LOCK):
    deps = {}
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        match = re.fullmatch(r"([A-Za-z0-9_.-]+)==([A-Za-z0-9_.!+\-]+)", line)
        require(match is not None, f"dependency is not exactly pinned: {line}")
        name, version = normalize_name(match[1]), match[2]
        require(name not in deps, f"duplicate dependency: {name}")
        deps[name] = version
    require(deps, "empty oracle dependency lock")
    return dict(sorted(deps.items()))


def installed_dependencies():
    # Bootstrap installer itself is not imported by the oracle. All oracle
    # distributions must be exactly the locked set, including transitives.
    return dict(sorted(
        (normalize_name(dist.metadata["Name"]), dist.version)
        for dist in importlib.metadata.distributions()
        if normalize_name(dist.metadata["Name"]) not in {"pip", "setuptools", "wheel"}
    ))


def verify_dependencies():
    expected = locked_dependencies()
    actual = installed_dependencies()
    require(actual == expected, f"oracle dependency versions differ: {actual}")
    print(f"Verified {len(actual)} installed/locked Python distributions")
    return actual


def git(frozen, *args):
    return subprocess.check_output(["git", "-C", str(frozen), *args])


def build_identity(frozen):
    frozen = frozen.resolve()
    commit = git(frozen, "rev-parse", "HEAD").decode().strip()
    require(commit == BASELINE, "wrong frozen Python commit")
    require(not git(frozen, "status", "--porcelain", "--untracked-files=no"),
            "frozen tracked checkout changed")
    paths = [path.decode("utf-8") for path in git(frozen, "ls-files", "-z").split(b"\0") if path]
    data = hash_files(frozen, [path for path in paths if path.startswith("data/")])
    # The frozen git tree covers all tracked sources. Hash actual bytes of all
    # tracked files as well (including checkout conversion, inputs, and code).
    frozen_files = hash_files(frozen, paths)
    generators = local_dependencies(HERE, ("evaluation_reference.py", "evaluation_cache.py"))
    generators.append(LOCK.name)
    return {
        "schema": SCHEMA,
        "frozen_commit": commit,
        "frozen_tree": git(frozen, "rev-parse", "HEAD^{tree}").decode().strip(),
        "frozen_data_sha256": digest_bytes(canonical(data)),
        "frozen_data_files": len(data),
        "frozen_checkout_sha256": digest_bytes(canonical(frozen_files)),
        "generators": hash_files(HERE, generators),
        "dependencies": locked_dependencies(),
        "python": {"version": sys.version, "implementation": sys.implementation.name,
                   "cache_tag": sys.implementation.cache_tag,
                   "pointer_bits": struct.calcsize("P") * 8,
                   "hash_seed": os.environ.get("PYTHONHASHSEED", "")},
        "platform": {"system": platform.system(), "release": platform.release(),
                     "version": platform.version(), "machine": platform.machine(),
                     "sys_platform": sys.platform,
                     "runner_os": os.environ.get("RUNNER_OS", ""),
                     "runner_arch": os.environ.get("RUNNER_ARCH", ""),
                     "image_os": os.environ.get("ImageOS", ""),
                     "image_version": os.environ.get("ImageVersion", "")},
    }


def key(identity):
    return SCHEMA + "-" + digest_bytes(canonical(identity))


def load_json(path):
    return json.loads(path.read_bytes())


def require_file(path):
    require(path.is_file() and not path.is_symlink(), f"missing or unsafe oracle file: {path.name}")
    require(path.stat().st_size > 0, f"empty oracle file: {path.name}")


def file_record(path):
    require_file(path)
    return {"bytes": path.stat().st_size, "sha256": digest_file(path)}


def inspect_outputs(directory, coverage=COVERAGE):
    """Validate format, exact frozen coverage/counts, and hash all export bytes.
    Stream JSONL: never load the full trace or a successful result into memory.
    """
    profile_path, trace_path, search_path = (directory / name for name in FILES)
    records = {name: file_record(directory / name) for name in (FILES[0], FILES[2])}
    require_file(trace_path)
    profiles = load_json(profile_path)
    require(isinstance(profiles, list) and len(profiles) == 4, "profile count")
    require({row.get("name") for row in profiles} == BASE_PROFILES, "profile names")
    profile_fields = {"name", "current_slot", "get_values", "refine", "grade", "slot_grades",
                      "weapon_levels", "armor_levels", "weapon_classes", "slot_items",
                      "enabled_skills", "used_skills", "pure_jobs", "variables"}
    require(all(set(row) == profile_fields for row in profiles), "profile format")
    search = load_json(search_path)
    require(isinstance(search, dict) and set(search) == {"summary", "scripts"}, "search format")
    require(search["summary"] == coverage, "frozen coverage contract changed")
    rows = search["scripts"]
    require(isinstance(rows, list) and all(isinstance(row, dict) for row in rows), "search scripts format")
    require(len(rows) == len({row["item"] for row in rows}), "duplicate search item")
    require(sum(row["attempted"] for row in rows) == coverage["targeted_contexts"], "search attempt count")
    require(sum(len(row["remaining"]) for row in rows) == coverage["remaining"], "search remaining count")
    terminations = Counter(row["termination"] for row in rows)
    require(all(terminations[k] == count for k, count in coverage["terminations"].items())
            and set(terminations) <= set(coverage["terminations"]), "search termination count")
    seen = set()
    base_counts = Counter()
    targets = 0
    steps = 0
    hash_trace = hashlib.sha256()
    length = 0
    targeted_by_item = Counter()
    with trace_path.open("rb") as stream:
        for raw in stream:
            hash_trace.update(raw)
            length += len(raw)
            row = json.loads(raw)
            require(isinstance(row, dict), "trace row format")
            item, profile = row.get("item"), row.get("profile")
            require(type(item) is int and item > 0 and isinstance(profile, str), "trace identity")
            require((item, profile) not in seen, "duplicate trace identity")
            seen.add((item, profile))
            if profile in BASE_PROFILES:
                require(set(row) == {"item", "profile", "steps"}, "base trace row format")
                base_counts[profile] += 1
            else:
                targets += 1
                require(set(row) == {"item", "profile", "base_profile", "patch", "steps"}
                        and profile == f"target-{targets}" and row["base_profile"] in BASE_PROFILES
                        and isinstance(row["patch"], list) and bool(row["patch"]), "target trace row format")
                targeted_by_item[item] += 1
            require(isinstance(row["steps"], list), "trace steps format")
            last = 0
            for step in row["steps"]:
                line = step.get("line")
                kind = step.get("kind")
                require(type(line) is int and line > last and kind in {"call", "condition", "assignment"}
                        and "value" in step, "trace step format/order")
                last = line
                if kind == "call":
                    require(set(step) == {"kind", "opcode", "value", "output", "state", "scalars", "line"}
                            and isinstance(step["opcode"], str)
                            and all(isinstance(step[k], list) for k in ("value","output","state","scalars")),
                            "call trace format")
                else:
                    require(set(step) == {"kind", "value", "line"}, "non-call trace format")
                steps += 1
    require(len(seen) == coverage["base_contexts"] + coverage["targeted_contexts"], "trace case count")
    per_profile = coverage["base_contexts"] // 4
    require(dict(base_counts) == dict.fromkeys(BASE_PROFILES, per_profile), "base profile census")
    require(targets == coverage["targeted_contexts"], "targeted trace count")
    require(targeted_by_item == Counter({row["item"]: row["attempted"] for row in rows if row["attempted"]}),
            "per-item targeted census")
    records[FILES[1]] = {"bytes": length, "sha256": hash_trace.hexdigest()}
    return {"files": records, "counts": {"profiles": len(profiles), "cases": len(seen),
            "trace_steps": steps, "base_contexts": sum(base_counts.values()),
            "targeted_contexts": targets}, "coverage": coverage}


def manifest_for(directory, identity, coverage=COVERAGE):
    return {"schema": SCHEMA, "key": key(identity), "identity": identity,
            **inspect_outputs(directory, coverage)}


def validate(directory, identity, coverage=COVERAGE):
    require_file(directory / MANIFEST)
    require({path.name for path in directory.iterdir()} == {*FILES, MANIFEST},
            "unexpected cached files (cache must contain only Python oracle)")
    manifest = load_json(directory / MANIFEST)
    require(isinstance(manifest, dict) and manifest.get("schema") == SCHEMA
            and manifest.get("key") == key(identity) and manifest.get("identity") == identity,
            "oracle manifest identity mismatch")
    require(manifest == manifest_for(directory, identity, coverage), "oracle manifest/integrity mismatch")
    return manifest


def materialize(cache, reference, manifest, mode):
    reference.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        shutil.copyfile(cache / name, reference / name)
    # Only this copy accompanies the fresh Rust artifacts; never cache results.
    (reference / "evaluation_oracle_manifest.json").write_bytes(canonical(manifest))
    (reference / "evaluation_cache_status.json").write_bytes(canonical({
        "mode": mode, "key": manifest["key"], "counts": manifest["counts"],
        "trace_sha256": manifest["files"][FILES[1]]["sha256"],
    }))
    print(f"Oracle {mode}: {manifest['counts']['cases']} cases, "
          f"{manifest['counts']['trace_steps']} steps, "
          f"trace SHA-256 {manifest['files'][FILES[1]]['sha256']}")


def seal(source, cache, identity, coverage=COVERAGE):
    """Publish only complete, validated exports, atomically within target/."""
    cache.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=cache.parent) as temp:
        staging = Path(temp) / "oracle"
        staging.mkdir()
        for name in FILES:
            require_file(source / name)
            shutil.copyfile(source / name, staging / name)
        manifest = manifest_for(staging, identity, coverage)
        (staging / MANIFEST).write_bytes(canonical(manifest))
        if cache.exists():
            shutil.rmtree(cache)
        staging.replace(cache)
    return manifest


def output(name, value):
    if path := os.environ.get("GITHUB_OUTPUT"):
        with open(path, "a", encoding="utf-8") as stream:
            stream.write(f"{name}={value}\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("identity", "verify-deps", "restore", "seal"))
    parser.add_argument("--frozen", type=Path)
    parser.add_argument("--cache-hit", default="")
    args = parser.parse_args()
    if args.command == "identity":
        identity = build_identity(args.frozen)
        IDENTITY.parent.mkdir(parents=True, exist_ok=True)
        IDENTITY.write_bytes(canonical(identity))
        output("key", key(identity))
        output("python", platform.python_version())
        print("Oracle key:", key(identity))
    elif args.command == "verify-deps":
        actual = verify_dependencies()
        require(actual == load_json(IDENTITY)["dependencies"], "identity/installed dependency mismatch")
    elif args.command == "restore":
        identity = load_json(IDENTITY)
        valid = False
        if args.cache_hit == "true":
            try:
                manifest = validate(CACHE, identity)
                materialize(CACHE, REFERENCE, manifest, "hit")
                valid = True
            except (ValueError, KeyError, TypeError, OSError, AttributeError) as error:
                print(f"::warning::Invalid exact oracle cache; regenerate: {error}")
        else:
            print("Oracle cache miss (no exact match)")
        if not valid and CACHE.exists():
            shutil.rmtree(CACHE)
        output("valid", str(valid).lower())
    elif args.command == "seal":
        identity = load_json(IDENTITY)
        # This command runs inside the same isolated venv as the generator.
        require(verify_dependencies() == identity["dependencies"], "identity/installed dependency mismatch")
        manifest = seal(REFERENCE, CACHE, identity)
        materialize(CACHE, REFERENCE, manifest, "generated")


if __name__ == "__main__":
    main()
