"""Prune only generated Rust baseline workflow artifacts, never runs/logs or source fixtures."""
import datetime as dt
import json
import os
import sys
import urllib.error
import urllib.request

BRANCH = "refactor/rust-baseline"
DESKTOP = "windows-desktop-x64-test"
GENERATED = {"windows-core", "twro-ruleset", "python-reference",
             "execution-reference", "loadout-fuzz"}
MAX_PAGES = 20
MAX_DELETIONS = 50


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
    desktop = sorted((a for a in scoped if a["name"] == DESKTOP
                      and completed[a["workflow_run"]["id"]] == "success"),
                     key=lambda a: (date(a["created_at"]), a["id"]), reverse=True)
    # Only prune old success packages once three actual packages are available.
    keep = {a["id"] for a in desktop[:3]}
    cutoff = now - dt.timedelta(days=7)
    selected = []
    for a in scoped:
        if a["workflow_run"]["id"] == current_id or a["id"] in keep:
            continue
        if (a["name"] == DESKTOP and len(keep) == 3
                and completed[a["workflow_run"]["id"]] == "success"):
            selected.append(a)
        elif (a["name"] in GENERATED or (a["name"] == DESKTOP and completed[a["workflow_run"]["id"]] != "success")) and date(a["created_at"]) < cutoff:
            selected.append(a)
    return sorted(selected, key=lambda a: (date(a["created_at"]), a["id"]))[:MAX_DELETIONS]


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
    artifacts.append(sample(16, 6, DESKTOP, 0))
    assert {a["id"] for a in select_artifacts(artifacts, runs, 6, True, now)} == {1, 2, 10, 15}
    # If no three successful packages exist, preserve the available successful ones
    # until normal retention expires; never accelerate deletion of the only one.
    assert not select_artifacts([sample(1, 1, DESKTOP, 8)], runs[:1], 6, False, now)
    print("artifact pruning policy self-test passed")


def main():
    self_test()
    if "--self-test" in sys.argv:
        return
    repo = os.environ["GITHUB_REPOSITORY"]
    if os.environ.get("GITHUB_REF") != f"refs/heads/{BRANCH}":
        raise SystemExit("not the Rust baseline branch; refusing to prune")
    token = os.environ["GH_TOKEN"]
    current_id = int(os.environ["GITHUB_RUN_ID"])
    api = f"https://api.github.com/repos/{repo}"
    headers = {"Authorization": f"Bearer {token}", "Accept": "application/vnd.github+json",
               "X-GitHub-Api-Version": "2022-11-28"}

    def request(path, method="GET"):
        req = urllib.request.Request(api + path, method=method, headers=headers)
        with urllib.request.urlopen(req, timeout=30) as response:
            return json.load(response) if method == "GET" else None

    def collect(path, key):
        result = []
        for page in range(1, MAX_PAGES + 1):
            data = request(path + ("&" if "?" in path else "?") + f"per_page=100&page={page}")
            result.extend(data[key])
            if len(data[key]) < 100 or len(result) >= data["total_count"]:
                return result
        # Do not prune when the complete set cannot be identified.
        raise RuntimeError("artifact maintenance listing exceeds pagination bound")

    runs = collect("/actions/workflows/rust-baseline.yml/runs?branch=refactor%2Frust-baseline",
                   "workflow_runs")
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
