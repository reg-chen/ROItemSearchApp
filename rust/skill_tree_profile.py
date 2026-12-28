"""Project the already-generated frozen skill reference into runtime-only data."""
import csv
import re
import json
import runpy
import sys
import yaml
from pathlib import Path
from prepare_data_profiles import source_sha

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core
import skill_client_data as client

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
# Independent NPC training: item 7776 describes teaching a special skill,
# +200 carry capacity per level up to level 10; the client skill entry and
# description match that value exactly. No occupation page contains this skill.
code = "ALL_INCCARRY"
info = client.parse_skill_info((root / "data/SkillInfoList.lub").read_text(encoding="utf-8-sig"))[code]
descs = client.parse_skill_descriptions((root / "data/SkillDescript.lub").read_text(encoding="utf-8-sig"))
item_source = (root / "data/iteminfo_new.lua").read_text(encoding="utf-8-sig")
item_block = re.search(r"(?m)^\t\[7776\] = \{[\s\S]*?^\t\},", item_source).group()
assert info["MaxLv"] == 10 and info["IsPassive"]
assert "負重量限制+200" in descs[code] and "負重量限制+2000" in descs[code]
assert "NPC會教你特殊的攜帶量增加技能" in item_block and "增加200" in item_block and "10等級" in item_block
assert not any(code in page for page in payload["sources"]["positions"].values())
with (root / "data/skillneme.csv").open(encoding="utf-8-sig", newline="") as stream:
    ids = {int(row["ID"]) for row in csv.DictReader(stream) if row["Code"] == code}
assert ids == {681}
independent_skills = [{"id": 681, "code": code, "maximum": info["MaxLv"], "source_item_id": 7776}]
source_paths = ["data/skillneme.csv", "data/iteminfo_new.lua", "data/SkillDescript.lub", "data/skill_tree.yml", "data/job_dict.py", "data/skilltreeview.lub", "data/SkillInfoList.lub", "skill_client_data.py", "ro_core.py"]
# Hash canonical Git blobs, not OS-dependent checkout bytes. The shared
# helper also rejects tracked modifications to the frozen source.
output = {"schema_version": 1, "source_sha256": {p: source_sha(root, p) for p in source_paths},
          "sources": payload["sources"], "jobs": out_jobs, "independent_skills": independent_skills}
destination = Path(sys.argv[3])
encoded = (json.dumps(output, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")
if sys.argv[4:] == ["--check"]:
    if destination.read_bytes() != encoded:
        raise ValueError("runtime skill tree profile differs from frozen source projection")
elif not sys.argv[4:]:
    destination.write_bytes(encoded)
else:
    raise ValueError("expected optional --check")
