import unittest

from evaluation_domains import candidates, dependency_expressions, dimensions, domain_size, mutate


def baseline():
    return {
        "name": "test", "current_slot": 4, "refine": {4: 12}, "grade": {4: 4},
        "slot_grades": {}, "pure_jobs": [0], "used_skills": [], "slot_items": {},
        "get_values": {}, "enabled_skills": {}, "variables": {"total_DEX": 100},
    }


class DomainTests(unittest.TestCase):
    def test_refine_and_job_dependencies(self):
        body = ("local temp = GetRefineLevel(GetLocation())\n"
                "if temp == 11 and GetPureJob() == 4008 then\n"
                "AddExtParam(1,41,7)\nend")
        exprs = dependency_expressions(body)
        base = baseline()
        axes = dimensions(exprs, base)
        self.assertEqual(axes["refine", 4], set(range(21)))
        self.assertEqual(axes["pure_jobs", 4008], {0, 1})
        rows = list(candidates(exprs, [base]))
        self.assertEqual(len(rows), domain_size(exprs, [base]))
        self.assertEqual(len(rows), 41)
        self.assertEqual(len({patch for _, patch in rows}), len(rows))
        self.assertIn((("pure_jobs", 4008, 1), ("refine", 4, 11)), [patch for _, patch in rows])

    def test_explicit_grade_presence(self):
        base = baseline()
        exprs = ["GetEquipGradeLevel(GetLocation()) == 3 and GetEquipGradeLevel(4) == 4"]
        rows = list(candidates(exprs, [base]))
        self.assertEqual(len(rows), 29)
        self.assertTrue(any(mutate(b, p)["grade"].get(4) == 3 and
                            mutate(b, p)["slot_grades"].get(4) == 4 for b, p in rows))
        self.assertEqual(base["slot_grades"], {})

    def test_category_and_threshold_domains(self):
        base = baseline()
        exprs = ["GetItemIDLocation(10) == 9999999999 and total_DEX >= 123"]
        axes = dimensions(exprs, base)
        self.assertEqual(axes["slot_items", 10], {0, 1, 9999999999})
        self.assertTrue({122, 123, 124} <= axes["variables", "total_DEX"])

    def test_check_job_group_and_mutation_isolation(self):
        base = baseline()
        axes = dimensions(["CheckJobGroup2() == 29 and GUSklv(5227)"], base)
        self.assertIn(29, axes["variables", "job_group2"])
        patch = [("variables", "job_group2", 29), ("used_skills", 5227, 1)]
        new = mutate(base, patch)
        self.assertEqual(new["variables"]["job_group2"], 29)
        self.assertEqual(new["used_skills"], [5227])
        self.assertNotIn("job_group2", base["variables"])
        self.assertEqual(base["used_skills"], [])


if __name__ == "__main__":
    unittest.main()
