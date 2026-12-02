"""Standard Quiver queries preserve list and Path identities around native draws."""
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.quiver import Quiver


class QuiverPathList(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def test_query_materialization_and_update_lifetime(self):
        fig, ax = plt.subplots()
        q = ax.quiver([0, 1], [0, 1], [1, 0], [0, 1], scale=1)
        self.assertIs(type(q.get_paths()), list)
        with patch.object(Quiver, '_make_verts', side_effect=AssertionError('old solver')):
            fig.canvas.draw()
            snapshot = q._paths
            self.assertNotIsInstance(snapshot, list)
            paths = q.get_paths()
            self.assertIs(type(paths), list)
            self.assertIs(paths, q.get_paths())
            self.assertIs(paths, q._paths)
            self.assertIs(paths[0], snapshot[0])
            self.assertIs(paths[:1][0], paths[0])
            vertices = paths[0].vertices.copy()
            q.set_UVC([0, 1], [1, 0])
            fig.canvas.draw()
            newer = q.get_paths()
            self.assertIs(type(newer), list)
            self.assertIsNot(newer, paths)
            np.testing.assert_array_equal(paths[0].vertices, vertices)
            self.assertIsNot(newer[0], paths[0])
            q.set_UVC([1, 1], [1, 1])
            fig.canvas.draw()
            # A native snapshot remains queryable after renderer resource release.
            plt.close(fig)
            final = q.get_paths()
            self.assertIs(type(final), list)
            self.assertEqual(len(final), 2)
            self.assertIs(final, q.get_paths())


if __name__ == '__main__':
    unittest.main()
