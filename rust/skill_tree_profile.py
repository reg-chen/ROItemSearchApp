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
skill_info = client.parse_skill_info((root / "data/SkillInfoList.lub").read_text(encoding="utf-8-sig"))
info = skill_info[code]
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
# Owner confirmed that these legacy skill observations can describe effects
# cast by others. They are neither learned points nor a grant to the player.
# Check exact official identity, active skill maximum and target description.
external_sources = [
    (148, "AC_CHARGEARROW", 1, "external_action", "命中的目標會受到ATK150%"),
    (5001, "GC_DARKCROW", 5, "target_effect", "被近距離物理攻擊時傷害加大"),
    (369, "PA_GOSPEL", 10, "party_effect", "隊員10種正面效果"),
    (5214, "AG_DEADLY_PROJECTION", 5, "target_effect", "魔法免疫能力無效"),
    (5269, "CD_MEDIALE_VOTUM", 5, "party_effect", "自己和隊員"),
    (5271, "CD_ARGUTUS_VITA", 5, "party_effect", "自己和隊員"),
    (5272, "CD_ARGUTUS_TELUM", 5, "party_effect", "自己和隊員"),
]
with (root / "data/skillneme.csv").open(encoding="utf-8-sig", newline="") as stream:
    codes = {}
    for row in csv.DictReader(stream):
        codes.setdefault(row["Code"], set()).add(int(row["ID"]))
external_observation_skills = []
for skill_id, skill_code, maximum, kind, evidence in external_sources:
    assert codes[skill_code] == {skill_id}
    assert skill_info[skill_code]["MaxLv"] == maximum and not skill_info[skill_code].get("IsPassive", False)
    assert evidence in descs[skill_code], skill_code
    external_observation_skills.append({"id": skill_id, "code": skill_code, "maximum": maximum, "kind": kind})
source_paths = ["data/skillneme.csv", "data/iteminfo_new.lua", "data/SkillDescript.lub", "data/skill_tree.yml", "data/job_dict.py", "data/skilltreeview.lub", "data/SkillInfoList.lub", "skill_client_data.py", "ro_core.py"]
# Hash canonical Git blobs, not OS-dependent checkout bytes. The shared
# helper also rejects tracked modifications to the frozen source.
display_positions = ro_core.stage19_parse_skill_treeview_text((root / "data/skilltreeview.lub").read_text(encoding="utf-8-sig"))
assert all(list(display_positions[stage]) == codes for stage, codes in payload["sources"]["positions"].items())
output = {"display_positions": display_positions, "schema_version": 1, "source_sha256": {p: source_sha(root, p) for p in source_paths},
          "sources": payload["sources"], "jobs": out_jobs, "independent_skills": independent_skills, "external_observation_skills": external_observation_skills}
destination = Path(sys.argv[3])
encoded = (json.dumps(output, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")
if sys.argv[4:] == ["--check"]:
    if destination.read_bytes() != encoded:
        raise ValueError("runtime skill tree profile differs from frozen source projection")
elif not sys.argv[4:]:
    destination.write_bytes(encoded)
else:
    raise ValueError("expected optional --check")
