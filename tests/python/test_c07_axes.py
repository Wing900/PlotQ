"""Pin official multi-Axes facts independently of collector expectations."""
import json
import unittest

import matplotlib as mpl
from matplotlib._pylab_helpers import Gcf

from tools.c07_api_probe.axes import collect_axes
from tools.c07_api_probe.common import validate_environment

MODES = ("none", "all", "row", "col", True)


def label(mode):
    return "true" if mode is True else mode


def shared(mode):
    return [[i == j or mode in (True, "all") or
             (mode == "row" and i // 2 == j // 2) or
             (mode == "col" and i % 2 == j % 2)
             for j in range(4)] for i in range(4)]


LIFECYCLE = {
    "axes.ratios": {"ratio_matches": True, "axes_count": 2},
    "axes.overlap": {"distinct": True, "overlap": True, "insertion_order": True, "draw_order": [1, 0]},
    "axes.resize": {"normalized_unchanged": True, "pixels_doubled": True},
    "axes.delete_recreate": {"old_absent": True, "old_not_sibling": True, "new_distinct": True, "axes_count": 2},
    "axes.clear": {"axes_count": 0, "old_absent": True},
    "axes.two_figures": {"other_axes_preserved": True, "other_line_preserved": True, "other_limits_preserved": True},
    "axes.outside": {"left_outside": True, "position_preserved": True},
}


class AxesTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        validate_environment()
        cls.managers = list(Gcf.get_all_fig_managers())
        cls.rc = mpl.rcParams.copy()
        cls.cases = collect_axes()
        cls.by_id = {case.case_id: case for case in cls.cases}

    def test_exact_catalog(self):
        shapes = {f"axes.shape.{r}x{c}.squeeze_{str(s).lower()}"
                  for r, c in ((1, 1), (1, 3), (3, 1), (2, 2)) for s in (True, False)}
        shares = {f"axes.share.{label(x)}.{label(y)}" for x in MODES for y in MODES}
        self.assertEqual(set(self.by_id), shapes | shares | set(LIFECYCLE))
        self.assertEqual(len(self.cases), 40)

    def test_shape_and_ownership(self):
        for (r, c), squeezed in (((1, 1), []), ((1, 3), [3]), ((3, 1), [3]), ((2, 2), [2, 2])):
            for squeeze in (True, False):
                name = f"axes.shape.{r}x{c}.squeeze_{str(squeeze).lower()}"
                expected = {"shape": squeezed if squeeze else [r, c], "owned": True, "unique_count": r * c}
                with self.subTest(case=name):
                    self.assertEqual(self.by_id[name].observed, expected)

    def test_all_sharing_combinations(self):
        for x in MODES:
            for y in MODES:
                name = f"axes.share.{label(x)}.{label(y)}"
                expected = {"x_shared": shared(x), "y_shared": shared(y),
                            "x_tickers_match": True, "y_tickers_match": True,
                            "x_limits_match": True, "y_limits_match": True,
                            "x_labels": [False, False, True, True] if x in (True, "all", "col") else [True] * 4,
                            "y_labels": [True, False, True, False] if y in (True, "all", "row") else [True] * 4,
                            "equal_limit_warning": True, "equal_limit_expanded": True}
                with self.subTest(case=name):
                    self.assertEqual(self.by_id[name].observed, expected)

    def test_lifecycle_and_layout(self):
        for name, expected in LIFECYCLE.items():
            with self.subTest(case=name):
                self.assertEqual(self.by_id[name].observed, expected)

    def test_computed_results_and_strict_json(self):
        self.assertTrue(all(case.passed for case in self.cases))
        records = [case.as_dict() for case in self.cases]
        self.assertEqual(json.loads(json.dumps(records, allow_nan=False)), records)

    def test_global_state_restored(self):
        self.assertEqual(Gcf.get_all_fig_managers(), self.managers)
        self.assertEqual(dict(mpl.rcParams), dict(self.rc))


if __name__ == "__main__":
    unittest.main()
