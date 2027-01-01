"""Bound Rust CI storage without deleting runs, logs, source fixtures or active caches."""
import datetime as dt
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

BRANCH = "refactor/rust-baseline"
DESKTOP = "windows-desktop-x64-test"
DESKTOP_NAMES = {DESKTOP, DESKTOP + ".zip"}
GENERATED = {"windows-core", "twro-ruleset", "python-reference",
             "execution-reference", "loadout-fuzz"}
MAX_PAGES = 20
MAX_DELETIONS = 50
KEEP_GENERATIONS = 1
CARGO_KEY = re.compile(r"cargo-v[12]-([A-Za-z0-9]+)-([A-Za-z0-9]+)-.+-(rust|reference|evaluation|loadout-fuzz)-[0-9a-f]{64}(?:-[0-9a-f]{64})?")
DESKTOP_KEY = re.compile(r"cargo-desktop-v[12]-([A-Za-z0-9]+)-([A-Za-z0-9]+)-.+-[0-9a-f]{64}(?:-[0-9a-f]{64})?")


def date(value):
    return dt.datetime.fromisoformat(value.replace("Z", "+00:00"))


def select_artifacts(artifacts, runs, current_id, current_validated, now):
    """Keep three successful desktop packages, recent diagnostics, and other workflows."""
    completed = {r["id"]: r["conclusion"] for r in runs
                 if r.get("head_branch") == BRANCH and r.get("status") == "completed"}
    if current_validated:
        completed[current_id] = "success"
    scoped = [a for a in artifacts
              if not a.get("expired")
              and (a.get("workflow_run") or {}).get("id") in completed
              and (a.get("workflow_run") or {}).get("head_branch") == BRANCH]
    desktop = sorted((a for a in scoped if a["name"] in DESKTOP_NAMES
                      and completed[a["workflow_run"]["id"]] == "success"),
                     key=lambda a: (date(a["created_at"]), a["id"]), reverse=True)
    # Only prune old success packages once three actual packages are available.
    keep = {a["id"] for a in desktop[:3]}
    cutoff = now - dt.timedelta(days=7)
    selected = []
    for a in scoped:
        if a["workflow_run"]["id"] == current_id or a["id"] in keep:
            continue
        if (a["name"] in DESKTOP_NAMES and len(keep) == 3
                and completed[a["workflow_run"]["id"]] == "success"):
            selected.append(a)
        elif (a["name"] in GENERATED or (a["name"] in DESKTOP_NAMES and completed[a["workflow_run"]["id"]] != "success")) and date(a["created_at"]) < cutoff:
            selected.append(a)
    return sorted(selected, key=lambda a: (date(a["created_at"]), a["id"]))[:MAX_DELETIONS]



def cache_group(key):
    """Only prune recognized compiler-cache generations on a live branch."""
    match = CARGO_KEY.fullmatch(key)
    if match:
        return match.groups()
    match = DESKTOP_KEY.fullmatch(key)
    if match:
        return (*match.groups(), "desktop")
    return None


def select_caches(caches, branches, runs, current_id):
    """Keep newest generation per platform/job; discard deleted branch caches."""
    if BRANCH not in branches:
        raise RuntimeError("baseline missing from branch listing; refusing cache cleanup")
    # Another queued/running run might be restoring or saving a cache.
    other_active = any(r["id"] != current_id and r.get("head_branch") == BRANCH
                       and r.get("status") != "completed" for r in runs)
    groups = {}
    selected = []
    for cache in caches:
        ref = cache.get("ref", "")
        if not ref.startswith("refs/heads/"):
            continue
        branch = ref.removeprefix("refs/heads/")
        if branch not in branches:
            # Only obsolete branch-scoped caches; pull-request refs are not branches.
            selected.append(cache)
        elif branch == BRANCH and not other_active:
            group = cache_group(cache["key"])
            if group is not None:
                groups.setdefault(group, []).append(cache)
    for group in groups.values():
        newest = sorted(group, key=lambda c: (date(c["created_at"]), c["id"]), reverse=True)
        selected.extend(newest[KEEP_GENERATIONS:])
    return sorted(selected, key=lambda c: (date(c["created_at"]), c["id"]))[:MAX_DELETIONS]


def cache_self_test():
    def cache(i, kind="rust", branch=BRANCH, platform="Windows-X64", key=None):
        if key is None:
            if kind == "desktop":
                key = f"cargo-desktop-v1-{platform}-1.100.1-x86_64-pc-windows-msvc-" + f"{i:064x}"
            else:
                key = f"cargo-v1-{platform}-1.100.1-x86_64-pc-windows-msvc-{kind}-" + "a"*64 + "-" + f"{i:064x}"
        return {"id": i, "key": key, "ref": f"refs/heads/{branch}",
                "created_at": f"2026-12-30T00:{i:02}:00Z"}
    branches = {BRANCH, "main", "feat/active"}
    baseline = [cache(i) for i in (1, 2, 3, 4)]
    baseline += [cache(i, "desktop") for i in (5, 6, 7)]
    # Old single-lock keys and new lock/source keys share the same retention group.
    baseline[5]["key"] += "-" + "b"*64
    baseline[6]["key"] += "-" + "c"*64
    baseline += [cache(8, "reference"), cache(9, "rust", platform="Linux-X64")]
    baseline[3]["key"] = baseline[3]["key"].replace("cargo-v1-", "cargo-v2-").rsplit("-", 1)[0]
    baseline[6]["key"] = baseline[6]["key"].replace("cargo-desktop-v1-", "cargo-desktop-v2-").rsplit("-", 1)[0]
    baseline += [cache(10, key="ro-frozen-loadout-corpus-v1-x"),
                 cache(11, key="ro-frozen-evaluation-oracle-v1-y"),
                 cache(12, key="setup-python-Windows-x64-python-3.12.10-pip-z"),
                 cache(13, key="unknown-cache"),
                 cache(14, branch="feat/active"),
                 cache(15, branch="main"),
                 cache(16, branch="refactor/rust-performance")]
    baseline.append({**cache(17), "ref": "refs/pull/1/merge"})
    runs = [{"id": 1, "head_branch": BRANCH, "status": "in_progress"}]
    assert {c["id"] for c in select_caches(baseline, branches, runs, 1)} == {1, 2, 3, 5, 6, 16}
    runs.append({"id": 2, "head_branch": BRANCH, "status": "queued"})
    assert {c["id"] for c in select_caches(baseline, branches, runs, 1)} == {16}
    assert not select_caches(baseline, branches | {"refactor/rust-performance"}, runs, 1)
    try:
        select_caches(baseline, {"main"}, runs, 1)
    except RuntimeError:
        pass
    else:
        raise AssertionError("missing baseline must fail closed")
    print("cache pruning policy self-test passed")


def self_test():
    now = dt.datetime(2026, 12, 31, tzinfo=dt.timezone.utc)
    runs = [{"id": i, "head_branch": BRANCH, "status": "completed", "conclusion": "success"}
            for i in range(1, 5)]
    runs += [{"id": 5, "head_branch": BRANCH, "status": "completed", "conclusion": "cancelled"}]
    def sample(i, run, name, age, branch=BRANCH):
        return {"id": i, "name": name, "created_at": (now-dt.timedelta(days=age)).isoformat(),
                "expired": False, "workflow_run": {"id": run, "head_branch": branch}}
    artifacts = [sample(i, i, DESKTOP, 5-i) for i in range(1, 5)]
    artifacts += [sample(10, 5, "loadout-fuzz", 8), sample(11, 5, "loadout-fuzz", 2),
                  sample(12, 5, "user-provided-test-data", 90),
                  sample(13, 1, DESKTOP, 99, "main"),
                  sample(14, 100, "loadout-fuzz", 90), sample(15, 5, DESKTOP, 9)]
    assert {a["id"] for a in select_artifacts(artifacts, runs, 6, False, now)} == {1, 10, 15}
    # Current validated package can become one of the three; it is never deleted.
    artifacts.append(sample(16, 6, DESKTOP + ".zip", 0))
    assert {a["id"] for a in select_artifacts(artifacts, runs, 6, True, now)} == {1, 2, 10, 15}
    # If no three successful packages exist, preserve the available successful ones
    # until normal retention expires; never accelerate deletion of the only one.
    assert not select_artifacts([sample(1, 1, DESKTOP, 8)], runs[:1], 6, False, now)
    print("artifact pruning policy self-test passed")


def main():
    self_test()
    cache_self_test()
    if "--self-test" in sys.argv:
        return
    repo = os.environ["GITHUB_REPOSITORY"]
    if os.environ.get("GITHUB_REF") != f"refs/heads/{BRANCH}":
        raise SystemExit("not the Rust baseline branch; refusing to prune")
    parser_mode = sys.argv[1:]
    if parser_mode not in ([], ["--caches"], ["--caches", "--dry-run"]):
        raise SystemExit("expected --caches [--dry-run] or --self-test")
    dry_run = "--dry-run" in parser_mode
    token = os.environ.get("GH_TOKEN") if dry_run else os.environ["GH_TOKEN"]
    current_id = int(os.environ["GITHUB_RUN_ID"])
    api = f"https://api.github.com/repos/{repo}"
    headers = {"Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28"}
    if token:
        headers["Authorization"] = f"Bearer {token}"

    def request(path, method="GET"):
        req = urllib.request.Request(api + path, method=method, headers=headers)
        with urllib.request.urlopen(req, timeout=30) as response:
            return json.load(response) if method == "GET" else None

    def collect(path, key=None):
        result = []
        for page in range(1, MAX_PAGES + 1):
            data = request(path + ("&" if "?" in path else "?") + f"per_page=100&page={page}")
            entries = data[key] if key else data
            result.extend(entries)
            if len(entries) < 100 or (key and len(result) >= data["total_count"]):
                return result
        # Do not prune when the complete set cannot be identified.
        raise RuntimeError("storage maintenance listing exceeds pagination bound")

    runs = collect("/actions/workflows/rust-baseline.yml/runs?branch=refactor%2Frust-baseline",
                   "workflow_runs")
    if "--caches" in parser_mode:
        caches = collect("/actions/caches", "actions_caches")
        branches = {branch["name"] for branch in collect("/branches")}
        chosen = select_caches(caches, branches, runs, current_id)
        # Recheck deleted refs before removing branch-scoped caches, in case one
        # was recreated while the complete inventory was being fetched.
        still_deleted = set()
        for branch in {c["ref"].removeprefix("refs/heads/") for c in chosen} - branches:
            try:
                request("/branches/" + urllib.parse.quote(branch, safe=""))
            except urllib.error.HTTPError as exc:
                if exc.code != 404:
                    raise
                still_deleted.add(branch)

        removed = 0
        removed_bytes = 0
        for cache in chosen:
            branch = cache["ref"].removeprefix("refs/heads/")
            if branch != BRANCH and branch not in still_deleted:
                continue
            if dry_run:
                print(f"Would remove cache {cache['id']} ({branch}, {cache['key']})")
                removed += 1
                removed_bytes += cache.get("size_in_bytes", 0)
                continue
            try:
                request(f"/actions/caches/{int(cache['id'])}", "DELETE")
                print(f"Removed cache {cache['id']} ({branch}, {cache['key']})")
                removed += 1
                removed_bytes += cache.get("size_in_bytes", 0)
            except urllib.error.HTTPError as exc:
                if exc.code != 404:
                    raise
        print(f"{'Would remove' if dry_run else 'Removed'} {removed} caches; live dependency/oracle caches and latest compiler generations preserved.")
        print(f"Cache inventory: {sum(c.get('size_in_bytes', 0) for c in caches) / 2**20:.1f} MiB before; {removed_bytes / 2**20:.1f} MiB {'selected' if dry_run else 'removed'}.")
        return

    artifacts = collect("/actions/artifacts", "artifacts")
    now = dt.datetime.now(dt.timezone.utc)
    chosen = select_artifacts(artifacts, runs, current_id,
                              os.environ.get("CURRENT_VALIDATED") == "true", now)
    for artifact in chosen:
        try:
            request(f"/actions/artifacts/{int(artifact['id'])}", "DELETE")
            print(f"Removed generated artifact {artifact['id']} ({artifact['name']})")
        except urllib.error.HTTPError as exc:
            if exc.code != 404:
                raise
    print(f"Selected {len(chosen)} artifacts; source fixtures and workflow history untouched.")


if __name__ == "__main__":
    main()
