import copy
import unittest
from types import SimpleNamespace

from equipment_fuzz import Generator, allowed_jobs, assign_slots, level_allowed, minimize, reviewed_combo_skill_ingress, reviewed_negative_skill_sp_ingress, signature


class ShrinkTests(unittest.TestCase):
    def test_job_and_level_fail_closed(self):
        jobs = {4252: {"name": "盧恩龍爵"}, 4255: {"name": "禁咒魔導士"},
                4307: {"name": "終極初學者"}}
        def info(text):
            return {"description": [text]}
        self.assertEqual(allowed_jobs(info("裝備 : ^777777盧恩龍爵^000000"), jobs), {4252})
        self.assertEqual(allowed_jobs(info("裝備 : 劍士系列"), jobs), {4252})
        self.assertEqual(allowed_jobs(info("裝備 : 盧恩龍爵、禁咒魔導士"), jobs), {4252, 4255})
        self.assertEqual(allowed_jobs(info("裝備 : 初學者以外的全職業"), jobs), {4252, 4255})
        self.assertEqual(allowed_jobs(info("裝備 : 盧恩騎士"), jobs), set())
        self.assertEqual(allowed_jobs(info("裝備 : 全職業但另有限制"), jobs), set())
        self.assertEqual(allowed_jobs(info("缺少職業欄位"), jobs), set())
        self.assertTrue(level_allowed(info("要求等級 : ^777777275^000000")))
        self.assertFalse(level_allowed(info("要求等級 : 276")))
        self.assertFalse(level_allowed(info("要求等級 : 不明")))

    def test_card_set_requires_real_distinct_hosts_and_holes(self):
        generator = Generator.__new__(Generator)
        generator.gear_locations = {10: [4, 5]}
        generator.card_locations = {90: [4], 91: [4], 92: [5]}
        generator.holes = {10: 1, 11: 2, 12: 1}
        generator.hosts = {(4252, 4, 2): [11], (4252, 4, 1): [11],
                           (4252, 5, 1): [12]}
        gear, cards = generator.place_set(4252, {10}, {90, 91, 92})
        self.assertEqual(gear, {5: 10, 4: 11})
        self.assertEqual(cards, {4: [90, 91], 5: [92]})
        self.assertIsNone(generator.place_set(4252, set(), {90, 91}, {4: 10}))
        self.assertIsNone(generator.place_set(4255, set(), {90, 91}))

    def test_combo_fallback_digit_ingress_requires_proof(self):
        label = "技能【技能ID 2484】傷害(裝備段)"
        oracle = SimpleNamespace(
            runtime=SimpleNamespace(data=SimpleNamespace(skill_map={})),
            numeric_entry=lambda _line, _combo: ((label, "%"), 20),
        )
        typed = ("Damage(SkillEquipment)", "Selected(Skill, 2484)", "Outgoing", "Percent")
        step = {"opcode": "AddDamage_SKID", "value": [1, 2484, 20]}
        bad = (("技能【技能ID", ""), 2484)
        self.assertEqual(reviewed_combo_skill_ingress(oracle, label + " +20%", step, typed, bad),
                         ((label, "%"), 20))
        self.assertIsNone(reviewed_combo_skill_ingress(oracle, label + " +20%", step, typed, (bad[0], 2485)))
        self.assertIsNone(reviewed_combo_skill_ingress(oracle, label + " +20%", {**step, "value": [1, 2485, 20]}, typed, bad))
        oracle.runtime.data.skill_map[2484] = "known"
        self.assertIsNone(reviewed_combo_skill_ingress(oracle, label + " +20%", step, typed, bad))

    def test_negative_skill_sp_ingress_requires_exact_proof(self):
        label = "技能【治療術】SP消耗"
        oracle = SimpleNamespace(
            runtime=SimpleNamespace(data=SimpleNamespace(skill_map={28: "治療術"})),
            numeric_entry=lambda line, combo: ((label, ""), -45) if line == label + " -45" and not combo else None,
        )
        typed = ("SpConsumption", "Selected(Skill, 28)", "Neutral", "Flat")
        step = {"opcode": "AddSkillSP", "value": [28, -45]}
        bad = ((label + " +", ""), -45)
        correct = ((label, ""), -45)
        self.assertEqual(reviewed_negative_skill_sp_ingress(oracle, label + " +-45", step, typed, bad), correct)
        self.assertIsNone(reviewed_negative_skill_sp_ingress(oracle, label + " +-45", step, typed, (bad[0], 45)))
        self.assertIsNone(reviewed_negative_skill_sp_ingress(oracle, label + " +-45", {**step, "value": [28, 45]}, typed, bad))
        self.assertIsNone(reviewed_negative_skill_sp_ingress(oracle, label + " +-45", {**step, "value": [29, -45]}, typed, bad))
        self.assertIsNone(reviewed_negative_skill_sp_ingress(oracle, label + " -45", step, typed, bad))

    def test_placement_backtracks(self):
        self.assertEqual(assign_slots({1, 2}, {1: [4, 5], 2: [4]}), {4: 2, 5: 1})

    def test_preserve_failure_signature_and_remove_unrelated_inputs(self):
        case = {"equipment": [
            {"slot": 4, "item": 1, "refine": 12, "grade": 3, "cards": [9, 8], "enchants": [None]},
            {"slot": 5, "item": 2, "refine": 10, "grade": 0, "cards": [], "enchants": []},
        ], "enabled_skills": {"5227": 4}, "used_skills": [5]}
        initial = copy.deepcopy(case)

        def evaluate(candidate):
            gear = candidate["equipment"]
            if any(piece["item"] == 1 and 9 in piece["cards"] and piece["refine"] == 12 for piece in gear):
                return {"difference": {"category": "scalar", "item": 1, "line": 20}}
            return {"difference": {"category": "other", "item": 2}}

        result = evaluate(case)
        reduced, proof, attempts, complete = minimize(case, result, evaluate, 128)
        self.assertEqual(signature(proof["difference"]), signature(result["difference"]))
        self.assertEqual(case, initial)
        self.assertTrue(complete)
        self.assertGreater(attempts, 0)
        self.assertEqual(reduced["equipment"], [
            {"slot": 4, "item": 1, "refine": 12, "grade": 0, "cards": [9, None], "enchants": [None]}
        ])
        self.assertEqual(reduced["enabled_skills"], {})
        self.assertEqual(reduced["used_skills"], [])

    def test_budget_is_hard_limit(self):
        case = {"equipment": [{"slot": 4, "item": 1, "refine": 12, "grade": 0, "cards": [], "enchants": []}],
                "enabled_skills": {}, "used_skills": []}
        result = {"difference": {"category": "test"}}
        _, _, attempts, complete = minimize(case, result, lambda _: result, 0)
        self.assertEqual(attempts, 0)
        self.assertFalse(complete)


if __name__ == "__main__":
    unittest.main()
