"""Regression tests for exact-key and fail-closed oracle cache handling."""
import copy
import json
from pathlib import Path
import tempfile
import unittest

import evaluation_cache as cache


COVERAGE = {
    "base_contexts": 4, "targeted_contexts": 1, "all_calls": 3,
    "base_covered": 2, "remaining": 0, "max_per_script": 512,
    "max_total": 150000,
    "terminations": {"covered": 1, "domain_exhausted": 0,
                     "per_script_limit": 0, "global_limit": 0},
}


class EvaluationCacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / "source"
        self.source.mkdir()
        self.cached = self.root / "cached"
        self.identity = {"frozen_commit": "test", "dependencies": {"test": "1"},
                         "generators": {"evaluation_domains.py": "test"}}
        profiles = [dict(name=name, current_slot=4, get_values={}, refine={}, grade={},
                         slot_grades={}, weapon_levels={}, armor_levels={}, weapon_classes={},
                         slot_items={}, enabled_skills={}, used_skills=[], pure_jobs=[], variables={})
                    for name in sorted(cache.BASE_PROFILES)]
        rows = [dict(item=1, profile=profile["name"], steps=[]) for profile in profiles]
        rows.append(dict(item=1, profile="target-1", base_profile="zero",
                         patch=[["get_values", 32, 10]],
                         steps=[dict(kind="call", opcode="AddExtParam", value=[1, 2],
                                     output=[], state=[], scalars=[], line=1)]))
        (self.source / cache.FILES[0]).write_text(json.dumps(profiles), encoding="utf-8")
        (self.source / cache.FILES[1]).write_text(
            "".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
        (self.source / cache.FILES[2]).write_text(json.dumps({
            "summary": COVERAGE, "scripts": [{"item": 1, "attempted": 1,
                                             "remaining": [], "termination": "covered"}],
        }), encoding="utf-8")
        self.manifest = cache.seal(self.source, self.cached, self.identity, COVERAGE)

    def test_exact_hit_and_materialization(self):
        self.assertEqual(cache.validate(self.cached, self.identity, COVERAGE), self.manifest)
        result = self.root / "reference"
        cache.materialize(self.cached, result, self.manifest, "hit")
        for name in cache.FILES:
            self.assertEqual((result / name).read_bytes(), (self.source / name).read_bytes())
        self.assertEqual(cache.load_json(result / "evaluation_cache_status.json")["counts"]["cases"], 5)
        self.assertEqual({p.name for p in self.cached.iterdir()}, {*cache.FILES, cache.MANIFEST})

    def test_wrong_identity(self):
        for field, value in (("frozen_commit", "new"), ("dependencies", {"test": "2"}),
                             ("generators", {"evaluation_domains.py": "new"})):
            other = copy.deepcopy(self.identity)
            other[field] = value
            self.assertNotEqual(cache.key(self.identity), cache.key(other))
            with self.assertRaises(ValueError):
                cache.validate(self.cached, other, COVERAGE)

    def test_valid_json_modified_bytes_rejected(self):
        path = self.cached / cache.FILES[0]
        path.write_bytes(path.read_bytes() + b" ")
        with self.assertRaises(ValueError):
            cache.validate(self.cached, self.identity, COVERAGE)

    def test_missing_or_truncated_trace_rejected(self):
        path = self.cached / cache.FILES[1]
        content = path.read_bytes()
        path.unlink()
        with self.assertRaises(ValueError):
            cache.validate(self.cached, self.identity, COVERAGE)
        path.write_bytes(content.splitlines(keepends=True)[0])
        with self.assertRaises(ValueError):
            cache.validate(self.cached, self.identity, COVERAGE)

    def test_extra_result_rejected(self):
        (self.cached / "evaluation_summary.json").write_text("{}")
        with self.assertRaises(ValueError):
            cache.validate(self.cached, self.identity, COVERAGE)

    def test_coverage_mismatch_rejected_even_at_seal(self):
        with self.assertRaises(ValueError):
            cache.seal(self.source, self.root / "bad", self.identity,
                       dict(COVERAGE, targeted_contexts=2))
        self.assertFalse((self.root / "bad").exists())

    def test_generator_dependencies_exclude_rust_and_unrelated_scripts(self):
        (self.root / "evaluation_reference.py").write_text("import evaluation_domains\n")
        (self.root / "evaluation_domains.py").write_text("from helper import value\n")
        (self.root / "helper.py").write_text("value = 1\n")
        (self.root / "unrelated.py").write_text("value = 3\n")
        (self.root / "lib.rs").write_text("old")
        paths = cache.local_dependencies(self.root, ["evaluation_reference.py"])
        self.assertEqual(paths, ["evaluation_domains.py", "evaluation_reference.py", "helper.py"])
        before = cache.hash_files(self.root, paths)
        (self.root / "lib.rs").write_text("new")
        self.assertEqual(cache.hash_files(self.root, paths), before)
        (self.root / "helper.py").write_text("value = 2\n")
        self.assertNotEqual(cache.hash_files(self.root, paths), before)

    def test_lock_requires_exact_unique_versions(self):
        lock = self.root / "requirements.lock"
        lock.write_text("Example_Package==1.0\n")
        self.assertEqual(cache.locked_dependencies(lock), {"example-package": "1.0"})
        for value in ("Example>=1.0", "example==1\nExample==2"):
            lock.write_text(value)
            with self.assertRaises(ValueError):
                cache.locked_dependencies(lock)


if __name__ == "__main__":
    unittest.main()
