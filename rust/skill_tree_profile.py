"""Project the already-generated frozen skill reference into runtime-only data."""
import hashlib
import json
import runpy
import sys
import yaml
from pathlib import Path

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core

reference = Path(sys.argv[2])
payload = json.loads(reference.read_text(encoding="utf-8"))
jobs = runpy.run_path(str(root / "data/job_dict.py"))["job_dict"]
# The frozen YAML explicitly hides the Novice page, but its inheritance
# declarations still establish which occupations inherit those skills.
# NV_TRICKDEAD is expressly excluded; do not infer other hidden skills.
skill_tree_source = root / "data/skill_tree.yml"
tree_yaml = skill_tree_source.read_text(encoding="utf-8")
yaml_jobs = {row["Job"]: row for row in yaml.safe_load(tree_yaml)["Body"]}
hidden = ["NV_BASIC", "NV_FIRSTAID"]
assert "#不顯示初學者技能" in tree_yaml
assert all(code in payload["sources"]["positions"]["Novice"] for code in hidden)
out_jobs = {}
for job_id, entry in jobs.items():
    chain = ro_core.stage19_get_job_chain(entry["id_jobneme"], jobs)
    points = [int(p) for p in entry["point"].split("/") if p.strip()]
    out_jobs[str(job_id)] = {
        "chain": chain,
        "points": points,
        "groups": ro_core.stage19_split_job_chain_to_groups(chain),
        "inherited_hidden": hidden if chain
            and yaml_jobs.get(chain[-1], {}).get("Inherit", {}).get("Novice") is True
            and "Novice" not in chain else [],
    }
source_paths = ["data/skill_tree.yml", "data/job_dict.py", "data/skilltreeview.lub", "data/SkillInfoList.lub", "skill_client_data.py", "ro_core.py"]
output = {"schema_version": 1, "source_sha256": {p: hashlib.sha256((root/p).read_bytes()).hexdigest() for p in source_paths},
          "sources": payload["sources"], "jobs": out_jobs}
Path(sys.argv[3]).write_text(json.dumps(output, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n", encoding="utf-8")
