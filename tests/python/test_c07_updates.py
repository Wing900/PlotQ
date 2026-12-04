"""Official-reference contracts, not PlotQ binding acceptance tests."""
import json
import unittest
from unittest.mock import patch

from tools.c07_api_probe.common import CaseResult, validate_environment
from tools.c07_api_probe.updates import collect_updates


EXPECTED = {
    "updates.copy_input": {"shared": False, "input_mutation_visible": False},
    "updates.getter_identity": {"same_original": True, "original_mutation_visible": True},
    "updates.cached_original_mutation": {"cached_unchanged": True, "recache_visible": True},
    "updates.strided_input": {"input_contiguous": False, "stored_shared": False, "processed_shared": False},
    "updates.empty_nonfinite": {"empty_shape": [0, 2], "finite_x": [True, False, False, True]},
    "updates.style_preserves_data": {"style_keeps_originals": True, "data_replaces_originals": True, "style_stale": True, "data_stale": True, "repeated_color_stale": True},
    "updates.callbacks": {"setter_notifications": 0, "explicit_notifications": 1},
    "updates.animated": {"normal_notifications": 1, "animated_notifications": 0},
    "updates.deferred_shape_error": {"setter_succeeded": True, "original_lengths": [3, 2], "processed_error": "ValueError"},
}


class UpdateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        validate_environment()
        cls.cases = collect_updates()

    def test_exact_cases_and_observations(self):
        self.assertEqual(len(self.cases), 9)
        self.assertEqual({c.case_id for c in self.cases}, set(EXPECTED))
        for case in self.cases:
            with self.subTest(case=case.case_id):
                self.assertEqual(case.expected, EXPECTED[case.case_id])
                self.assertEqual(case.observed, EXPECTED[case.case_id])
                self.assertTrue(case.passed)

    def test_strict_json(self):
        payload = [case.as_dict() for case in self.cases]
        self.assertEqual(json.loads(json.dumps(payload, allow_nan=False)), payload)

    def test_pass_is_computed(self):
        self.assertFalse(CaseResult("negative", {"value": 1}, {"value": 2}).passed)
        self.assertTrue(CaseResult("positive", {"value": 1}, {"value": 1}, {"raw": 1.00001}).passed)

    def test_wrong_version_rejected(self):
        with patch("matplotlib.__version__", "0.0"):
            with self.assertRaisesRegex(RuntimeError, "Matplotlib"):
                validate_environment()


if __name__ == "__main__":
    unittest.main()
