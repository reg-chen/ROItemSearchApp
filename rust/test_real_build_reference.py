from collections import Counter
from types import SimpleNamespace
import unittest

from real_build_reference import Oracle, Reject, load_build


class SanitizerTests(unittest.TestCase):
    def setUp(self):
        self.oracle = Oracle.__new__(Oracle)
        self.oracle.names = Counter({"Public item": 1})
        self.oracle.skills = {"Public skill"}
        self.oracle.opcodes = {"EnableSkill": 2}
        self.oracle.formula_names = {"Sklv", "GSklv", "GUSklv"}
        self.oracle.core = SimpleNamespace(CHARACTER_BUILD_SCHEMA="ROItemSearchApp.CharacterBuild")

    def test_only_numeric_lua_kept(self):
        result, counts = self.oracle.sanitize({
            "技能_note": "EnableSkill(42, 3)\n個人備註",
            "頭上_equip": "Public item",
            "_roitemsearch_combat": {
                "formula_override": "GSklv(42) * Sklv",
                "monster": {"monster_id": 1001, "name": "custom label"},
            },
        })
        self.assertEqual(result["技能_note"], "EnableSkill(42, 3)")
        self.assertEqual(result["_roitemsearch_combat"]["monster"], {"monster_id": 1001})
        self.assertEqual(counts, {"note_text_lines": 1, "monster_name_fields": 1})

    def test_unknown_fields_and_names_rejected(self):
        for build in (
            {"nickname": "private"},
            {"頭上_equip": "unverified custom label"},
            {"_roitemsearch_combat": {"monster": {"unknown": "private"}}},
            {"技能_note": 'EnableSkill(42, 3)\nunknown(5)'},
            {"技能_note": 'EnableSkill(42, "private")'},
            {"_roitemsearch_combat": {"formula_override": "private_name + 1"}},
            {"_roitemsearch_combat": {"formula_override": "GSklv(Sklv)"}},
        ):
            with self.subTest(field=next(iter(build))):
                with self.assertRaises(Reject):
                    self.oracle.sanitize(build)

    def test_duplicate_json_field_rejected(self):
        with self.assertRaises(Reject):
            load_build('{"STR": "1", "STR": "2"}')
