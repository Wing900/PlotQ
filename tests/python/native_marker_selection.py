"""Native marker boundary and cold/update guards; run with the candidate wheel."""
import unittest
from unittest.mock import patch

import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx import _native
from matplotlib_gx.frontend.artists.linemarker import _selection
from matplotlib_gx.frontend.backend import FigureCanvasGX


class NativeMarkerSelection(unittest.TestCase):
    def setUp(self):
        self.session = _native.CollectionSession()

    def tearDown(self):
        self.session.close()

    def select(self, points, every):
        mode, parameters = _selection(every)
        return self.session.select_markers(points, mode, parameters,
                                           (1., 0., 0., 1., 0., 0.), (1., 0.))

    def test_index_declarations_and_strided_ownership(self):
        points = np.array([[0., 0.], [1., 2.], [np.nan, 0.], [3., 4.], [4., 5.]])
        cases = [(None, [0, 1, 3, 4]), (2, [0, 4]),
                 (slice(None, None, -1), [4, 3, 1, 0]),
                 ((-2, -2), [3, 1]), ([-1, 0, 3, 3], [4, 0, 3, 3]),
                 ([True, False, True, True, False], [0, 3]),
                 (np.array([True, False, False, False, True]), [0, 4]),
                 ([], []), (10**100, [0]), (slice(-10**100, 10**100, 1), [0, 1, 3, 4])]
        for every, indices in cases:
            with self.subTest(every=every):
                np.testing.assert_array_equal(self.select(points, every), points[indices])
        selected = self.select(points[::-1], [-1, 0])
        np.testing.assert_array_equal(selected, points[[0, 4]])
        points[:] = 99
        np.testing.assert_array_equal(selected, [[0., 0.], [4., 5.]])

    def test_distance_ties_and_invalid_declarations(self):
        points = np.array([[0., 0.], [0., 0.], [2., 0.], [2., 0.], [4., 0.]])
        np.testing.assert_array_equal(self.select(points, (1., 2.)), [[0., 0.], [2., 0.]])
        for every in (0, (0., 0.), (0., 2), (1, 2, 3), [99], [True], [1.5]):
            with self.subTest(every=every), self.assertRaises((ValueError, TypeError)):
                self.select(points, every)

    def test_closed_session_rejects_sampling(self):
        self.session.close()
        with self.assertRaises(RuntimeError):
            self.select(np.zeros((2, 2)), None)

    def test_cold_and_updated_draws_do_not_call_official_sampler(self):
        figure = Figure(figsize=(4, 3), dpi=100)
        canvas = FigureCanvasGX(figure)
        try:
            ax = figure.subplots()
            line, = ax.plot([0., 1., 2., 3.], [0., 2., 1., 3.], marker='o', markevery=.1)
            with (patch('matplotlib.lines._mark_every_path', side_effect=AssertionError('official sampler')),
                 patch('matplotlib_gx.frontend.artists.linemarker._mark_every_path',
                       side_effect=AssertionError('captured official sampler'), create=True)):
                canvas.draw()
                line.set_data([0., 1., 2., 4.], [1., np.nan, 2., 0.])
                canvas.draw()
                ax.set_xlim(-1., 7.)
                canvas.draw()
                line.set_markevery([0, 2, 3])
                line.set_markersize(10)
                figure.set_dpi(144)
                canvas.draw()
                canvas.draw()
                self.assertEqual(canvas.buffer_rgba().shape, (432, 576, 4))
        finally:
            canvas.close()


if __name__ == '__main__':
    unittest.main()
