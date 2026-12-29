"""Export raw client tables and independent Python results for CI."""
import json
import runpy
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root))
import ro_core as core
import skill_client_data as client

data = root / "data"
jobs = runpy.run_path(str(data / "job_dict.py"))["job_dict"]
positions = core.stage19_parse_skill_treeview_text(
    (data / "skilltreeview.lub").read_text(encoding="utf-8-sig")
)
info = client.parse_skill_info((data / "SkillInfoList.lub").read_text(encoding="utf-8-sig"))
expected = client.build_client_skill_trees(info, positions, jobs)
chains = {job: [job] for job in positions}
for entry in jobs.values():
    job = entry.get("id_jobneme")
    if job:
        prior = str(entry.get("id_jobneme_OL") or "").split("/")
        chains[job] = [stage for stage in prior if stage] + [job]


def needs(table):
    return [
        {"code": client.normalize_skill_code(pair[1]), "level": pair.get(2, 1)}
        for pair in table.values() if isinstance(pair, dict) and 1 in pair
    ]


codes = {row["Name"] for tree in expected.values() for row in tree["tree"]}
definitions = {}
for code in codes:
    source = info[code]
    definitions[code] = {
        "maximum": source["MaxLv"],
        "quest": source.get("Type") in ("Quest", "Soul"),
        "defaults": needs(source.get("_NeedSkillList", {})),
        "overrides": {key: needs(value) for key, value in source.get("NeedSkillList", {}).items()},
    }

payload = {
    "sources": {
        "positions": {stage: list(rows) for stage, rows in positions.items()},
        "extras": client.EXTRA_JOB_SKILLS,
        "definitions": definitions,
    },
    "chains": chains,
    "expected": {job: tree["tree"] for job, tree in expected.items()},
}
out = Path(__file__).resolve().parent / "target" / "reference" / "skills.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
