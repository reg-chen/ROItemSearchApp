import json
from pathlib import Path
import tempfile
import unittest

import loadout_cache as cache


class Generator:
    combos = {90: [(1, {4: 20}, {})]}

    def case(self, seed, index, rng, targeted):
        return {
            "schema": "ro-equipment-fuzz-v1", "baseline": cache.BASELINE,
            "seed": seed, "index": index, "targeted_combo": targeted, "job_id": 1,
            "equipment": [{"slot": 4, "item": 20, "refine": 0, "grade": 0,
                           "cards": [], "enchants": []}],
            "get_values": {19: 1}, "variables": {}, "enabled_skills": {},
            "used_skills": [], "pure_jobs": [1],
        }


class Oracle:
    def run(self, case):
        ordinary = {"slot": 4, "item": 20, "combo": False, "steps": [], "lines": []}
        effects = [ordinary]
        if case["targeted_combo"] is not None:
            effects.append({**ordinary, "item": 90, "combo": True})
        return {"prepass": [ordinary], "effects": effects,
                "enabled_skills": {12: 2}, "used_skills": []}


class LoadoutCacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name) / "corpus"
        self.identity = {"schema": cache.SCHEMA, "corpus": {"seeds": [1, 2], "cases_per_seed": 2, "eligible_sets": 1}}
        self.manifest = cache.write_corpus(self.directory, self.identity, Oracle(), Generator())

    def test_exact_snapshot_census(self):
        self.assertEqual(cache.validate(self.directory, self.identity), self.manifest)
        self.assertEqual(self.manifest["counts"]["cases"], 4)
        self.assertEqual(self.manifest["counts"]["targeted_sets"], 2)
        self.assertEqual(self.manifest["counts"]["per_seed"], {"1": 2, "2": 2})
        self.assertEqual({p.name for p in self.directory.iterdir()},
                         {cache.CORPUS, cache.ELIGIBLE, cache.MANIFEST})

    def test_identity_changes(self):
        other = {**self.identity, "corpus": {"seeds": [1, 3], "cases_per_seed": 2, "eligible_sets": 1}}
        self.assertNotEqual(cache.corpus_key(other), cache.corpus_key(self.identity))
        with self.assertRaises(ValueError):
            cache.validate(self.directory, other)

    def test_changed_snapshot_not_accepted(self):
        path = self.directory / cache.CORPUS
        path.write_bytes(path.read_bytes().replace(b'"12":2', b'"12":3', 1))
        with self.assertRaises(ValueError):
            cache.validate(self.directory, self.identity)

    def test_missing_case_not_accepted(self):
        path = self.directory / cache.CORPUS
        path.write_bytes(b"".join(path.read_bytes().splitlines(keepends=True)[:-1]))
        with self.assertRaises(ValueError):
            cache.validate(self.directory, self.identity)

    def test_missing_target_combo_not_accepted(self):
        path = self.directory / cache.CORPUS
        rows = list(cache.read_rows(self.directory))
        rows[0]["python"]["effects"].pop()
        path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
        with self.assertRaises(ValueError):
            cache.validate(self.directory, self.identity)

    def test_result_files_not_accepted(self):
        (self.directory / "summary.json").write_text("{}")
        with self.assertRaises(ValueError):
            cache.validate(self.directory, self.identity)


if __name__ == "__main__":
    unittest.main()
