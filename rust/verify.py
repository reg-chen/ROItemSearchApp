"""Run against a checkout of BASELINE with its Python dependencies installed."""
import json
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
here = Path(__file__).resolve().parent
revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
if revision != (here / "BASELINE").read_text().strip():
    raise ValueError(f"Wrong reference revision {revision}")
sys.path.insert(0, str(root))

import ro_core as core
import project_image
from PySide6.QtGui import QImage

fixtures = here / "fixtures"
out = here / "target" / "reference"
out.mkdir(parents=True, exist_ok=True)
project = project_image.read_project(fixtures / "build.json")
build = core.CharacterBuild.from_dict(project)
if build.to_dict() != project:
    raise ValueError("CharacterBuild v2 round trip failed")

# Use the original encoder and reader with a deterministic cover.
def cover(report):
    image = QImage(8, 8, QImage.Format.Format_RGB32)
    image.fill(0xffffffff)
    return image


project_image.render_report = cover
png = out / "build.png"
project_image.save_project(png, project, {})
if project_image.read_project(png) != project:
    raise ValueError("Embedded project differs from JSON")

rows = []
for level in range(3):
    for refine in range(21):
        bonus = core.calculate_armor_refine_bonus(refine, level)
        rows.append(f"{refine},{level},{round(bonus['DEF'] * 10)},{bonus['RES']}")
if rows != (fixtures / "armor.csv").read_text().splitlines():
    raise ValueError("Armor regression")

runtime = core.build_production_core_runtime(root / "data")
slots = [
    core.EquipmentSlotInput(f"slot{slot}", slot, runtime.data.parsed_items[item]["name"], 4, [], "")
    for item, slot in [(400991, 10), (550177, 4)]
]
results = {}
for checked in [False, True]:
    request = core.EquipmentEffectRequest(
        slots=slots, enabled_skill_names=["突破規矩"] if checked else [],
        get_values={19: 4307}, refine_inputs={10: 12, 4: 12},
        ignore_slot_restrictions=True,
    )
    result = core.calculate_equipment_effects(
        request, data=runtime.data, context=core.CalculationContext(),
        dependencies=core.fork_core_dependencies(runtime.core.dependencies),
    )
    key = ("技能【龍捲風暴】傷害(裝備段)", "%")
    values = [value for value, _ in result.legacy_effect_dict.get(key, [])]
    if 2000005198 not in result.triggered_combo_ids or values != ([84] if checked else []):
        raise ValueError(f"Unexpected combo result {checked=} {values=}")
    results["on" if checked else "off"] = values
(out / "combo.json").write_text(json.dumps(results), encoding="utf-8")
