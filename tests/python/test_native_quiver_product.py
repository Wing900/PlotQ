"""Native Quiver cold/update guards on an installed real wheel."""
import contextlib
import unittest
from unittest.mock import patch

import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.quiver import Quiver
from matplotlib_gx.frontend.artists.paths import _PathsAdapter


def forbidden(*args, **kwargs):
    raise AssertionError('legacy Quiver/path computation entered')


@contextlib.contextmanager
def guards():
    with contextlib.ExitStack() as stack:
        for name in ('_init', '_make_verts', '_h_arrows', '_angles_lengths'):
            stack.enter_context(patch.object(Quiver, name, forbidden))
        stack.enter_context(patch.object(_PathsAdapter, '_sync_geometry', forbidden))
        yield


class NativeQuiverProduct(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def scene(self):
        fig, ax = plt.subplots(figsize=(5, 4), dpi=100)
        ax.set(xlim=(-2, 2), ylim=(-1.5, 1.5), title='Native vector field', xlabel='x', ylabel='y')
        q = ax.quiver([-.8, .2, .8], [0, .2, -.3],
                      np.ma.array([1., .0001, .5], mask=[False, False, True]),
                      [0., .0002, .7], angles='xy', scale_units='xy', scale=2,
                      width=.025, color='red', edgecolor='black', linewidth=.5)
        return fig, ax, q

    def test_cold_data_style_view_dpi_and_queries_avoid_old_solver(self):
        fig, ax, q = self.scene()
        with guards():
            fig.canvas.draw()
            initial = fig.canvas.buffer_rgba().copy()
            paths = q.get_paths()
            self.assertEqual(len(paths), 3)
            self.assertIs(paths[0], paths[0])
            self.assertEqual(paths[-1].vertices.shape, (8, 2))
            self.assertTrue(np.isnan(paths[-1].vertices).all())
            self.assertEqual(len(paths[:2]), 2)
            adapter = fig.canvas._gx_path_adapters[q]
            materialized = adapter.native.query_materialize_paths()
            self.assertIs(type(materialized), list)
            self.assertIs(materialized, adapter.native.query_materialize_paths())
            self.assertIs(materialized[0], paths[0])
            before = adapter.native.info()['solves']
            q.set_facecolor('blue')
            fig.canvas.draw()
            self.assertEqual(adapter.native.info()['solves'], before)
            self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'], 0)
            self.assertFalse(np.array_equal(initial, fig.canvas.buffer_rgba()))
            q.set_UVC([.2, .4, .1], [.8, .5, .2])
            q.set_offsets([[.4, -.5], [-.8, .2], [.7, .3]])
            fig.canvas.draw()
            self.assertGreater(adapter.native.info()['solves'], before)
            # View-only invalidation reuses the owned native source payload.
            with patch.object(adapter, '_declaration', forbidden):
                ax.set_xlim(2, -2)
                fig.canvas.draw()
                fig.set_dpi(150)
                fig.canvas.draw()
                q.pivot = 'tip'
                q.headwidth = 4
                fig.canvas.draw()
            fig.canvas.draw()
            self.assertEqual(fig.canvas._gx_receipt['quiver_solve_ns'], 0)

    def test_invalid_style_preserves_resources_and_recovers(self):
        fig, ax, q = self.scene()
        with guards():
            fig.canvas.draw()
            adapter = fig.canvas._gx_path_adapters[q]
            items = adapter.native.items()
            paths = fig.canvas._gx_fills.stats()['live_paths']
            q.set_linewidth(-1)
            with self.assertRaises(ValueError):
                fig.canvas.draw()
            self.assertEqual(adapter.native.items(), items)
            self.assertEqual(fig.canvas._gx_fills.stats()['live_paths'], paths)
            q.set_linewidth(1)
            fig.canvas.draw()
            q.remove()
            fig.canvas.draw()
            self.assertNotIn(q, fig.canvas._gx_path_adapters)

    def test_external_revision_conflict_precedes_batch_replacement(self):
        fig, ax, q = self.scene()
        with guards():
            fig.canvas.draw()
            adapter = fig.canvas._gx_path_adapters[q]
            fills = fig.canvas._gx_fills
            fill_id = next(identity for kind, identity in adapter.native.items() if kind == 'fill')
            revision = fills.info(fill_id)['revision']
            fills.set_color(fill_id, revision, (0, 255, 0, 255))
            before = fills.stats()['live_paths']
            solves = adapter.native.info()['solves']
            q.set_UVC([.2, .3, .4], [.5, .6, .7])
            with self.assertRaisesRegex(ValueError, 'revision conflict'):
                fig.canvas.draw()
            self.assertEqual(fills.stats()['live_paths'], before)
            self.assertEqual(adapter.native.info()['solves'], solves)


if __name__ == '__main__':
    unittest.main()
