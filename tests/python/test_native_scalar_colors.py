"""Independent official ScalarMappable results and native compatibility owner."""
import unittest
from unittest.mock import patch

import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from matplotlib import colors
import numpy as np

from matplotlib_gx import _native
from matplotlib_gx.frontend.scalar_colors import declaration, update_scalarmappable, _OWNERS


class NativeScalarColors(unittest.TestCase):
    def test_builtin_norms_dtype_mask_and_alpha(self):
        factories = (
            lambda: colors.Normalize(-2, 8), lambda: colors.CenteredNorm(3, 5),
            lambda: colors.TwoSlopeNorm(1, -2, 8), lambda: colors.PowerNorm(.6, -2, 8),
            lambda: colors.LogNorm(.1, 100), lambda: colors.SymLogNorm(2, vmin=-2, vmax=8),
            lambda: colors.AsinhNorm(2, -2, 8), lambda: colors.NoNorm(),
            lambda: colors.BoundaryNorm([-2, 0, 2, 8], 8),
            lambda: colors.BoundaryNorm([8, 2, 0, -2], 8),
        )
        cmap = colors.ListedColormap([(i/7, 1-i/7, .25, .8) for i in range(8)])
        cmap.set_under('red'); cmap.set_over('blue'); cmap._ensure_inited()
        for factory in factories:
            for dtype in (np.float16, np.float32, np.float64, np.int16, np.int64):
                norm = factory()
                values = np.ma.array([-2, -1, 0, 1, 2, 8, 20], dtype=dtype,
                                     mask=[False, False, False, False, False, False, True])
                for alpha in (None, .3):
                    with self.subTest(norm=type(norm).__name__, dtype=dtype, alpha=alpha):
                        expected = cmap(norm(values), alpha=alpha)
                        owner = _native.ScalarMapping(values.data, values.mask, declaration(norm),
                            cmap._lut, np.asarray([] if alpha is None else alpha, dtype=np.float64))
                        np.testing.assert_array_equal(owner.query_rgba(), expected)
                        self.assertIs(owner.query_rgba(), owner.query_rgba())

    def test_integer_index_range_and_nan_clip_bounds(self):
        cmap = colors.ListedColormap(['red', 'blue'])
        cmap._ensure_inited()
        for values, norm in (
            (np.array([0, 1, 2, 2**64-1], dtype=np.uint64), colors.NoNorm()),
            (np.array([0., 1., np.nan]), colors.Normalize(np.nan, 2, clip=True)),
        ):
            owner = _native.ScalarMapping(values, False, declaration(norm), cmap._lut,
                                          np.empty(0, dtype=np.float64))
            np.testing.assert_array_equal(owner.query_rgba(), cmap(norm(values)))

    def test_collection_hot_identity_restyle_and_custom_callback(self):
        fig, ax = plt.subplots()
        try:
            artist = ax.scatter([0, 1, 2], [2, 1, 0], c=[0., .5, 1.],
                                norm=colors.Normalize(0, 1), alpha=np.array([.2, .5, .8]))
            artist.update_scalarmappable()
            expected = artist.get_facecolors().copy()
            with patch.object(colors.Normalize, '__call__', side_effect=AssertionError('legacy norm solver')):
                update_scalarmappable(artist)
                np.testing.assert_array_equal(artist.get_facecolors(), expected)
                first = artist.get_facecolors()
                owner = _OWNERS[artist]['owner']
                update_scalarmappable(artist)
                self.assertIs(artist.get_facecolors(), first)
                self.assertIs(_OWNERS[artist]['owner'], owner)
                artist.norm.vmax = 2.
                update_scalarmappable(artist)
                self.assertIsNot(_OWNERS[artist]['owner'], owner)
            class Custom(colors.Normalize):
                calls = 0
                def __call__(self, value, clip=None):
                    self.calls += 1
                    return super().__call__(value, clip)
            custom = Custom(0, 1)
            artist.set_norm(custom)
            update_scalarmappable(artist)
            self.assertGreater(custom.calls, 0)
            self.assertNotIn(artist, _OWNERS)
        finally:
            plt.close(fig)

    def test_invalid_norm_is_atomic_and_set_array_replaces_mask(self):
        fig, ax = plt.subplots()
        try:
            artist = ax.scatter([0, 1, 2], [0, 1, 2], c=[0., .5, 1.],
                                norm=colors.Normalize(0, 1))
            update_scalarmappable(artist)
            old_owner = _OWNERS[artist]['owner']
            old_colors = artist.get_facecolors()
            artist.norm.vmin = 2.
            with self.assertRaises(ValueError):
                update_scalarmappable(artist)
            self.assertIs(_OWNERS[artist]['owner'], old_owner)
            self.assertIs(artist.get_facecolors(), old_colors)
            artist.norm.vmin = 0.
            artist.norm.vmax = 2.
            update_scalarmappable(artist)
            self.assertIsNot(_OWNERS[artist]['owner'], old_owner)
            replacement = np.ma.array([1., .25, .75], mask=[False, True, False])
            artist.set_array(replacement)
            update_scalarmappable(artist)
            expected = artist.cmap(artist.norm(artist.get_array()))
            np.testing.assert_array_equal(artist.get_facecolors(), expected)
            self.assertEqual(artist.get_facecolors()[1, 3], 0.)
            # The public setter copies caller storage; later mutations of the
            # caller's array cannot mutate the native accepted source.
            accepted = artist.get_facecolors().copy()
            replacement[:] = 100.
            replacement.mask = False
            update_scalarmappable(artist)
            np.testing.assert_array_equal(artist.get_facecolors(), accepted)
            artist.set_array(replacement)
            update_scalarmappable(artist)
            np.testing.assert_array_equal(artist.get_facecolors(), artist.cmap(artist.norm(artist.get_array())))
        finally:
            plt.close(fig)

    def test_autoscale_callback_changes_declaration_before_publication(self):
        results = []
        for native in (False, True):
            fig, ax = plt.subplots()
            try:
                artist = ax.scatter([0, 1, 2], [0, 1, 2], c=[0., .5, 1.],
                                    norm=colors.Normalize(0, 1))
                artist.norm.vmin = artist.norm.vmax = None
                events = []
                def callback():
                    events.append((artist.norm.vmin, artist.norm.vmax))
                    if artist.norm.vmin is not None and artist.norm.vmax is None:
                        artist.norm.vmax = 10.
                artist.norm.callbacks.connect('changed', callback)
                if native:
                    update_scalarmappable(artist)
                else:
                    artist.update_scalarmappable()
                results.append((artist.get_facecolors().copy(), artist.norm.vmin, artist.norm.vmax, events))
                if native:
                    owner = _OWNERS[artist]['owner']
                    update_scalarmappable(artist)
                    self.assertIs(owner, _OWNERS[artist]['owner'])
            finally:
                plt.close(fig)
        np.testing.assert_array_equal(results[0][0], results[1][0])
        self.assertEqual(results[0][1:], results[1][1:])

    def test_autoscale_callback_reentry_is_bounded(self):
        fig, ax = plt.subplots()
        try:
            artist = ax.scatter([0, 1, 2], [0, 1, 2], c=[0., .5, 1.],
                                norm=colors.Normalize(0, 1))
            artist.norm.vmin = artist.norm.vmax = None
            events = []
            def callback():
                events.append((artist.norm.vmin, artist.norm.vmax))
                if len(events) > 2:
                    self.fail('autoscale callback recursion exceeded one bounds publication')
                update_scalarmappable(artist)
            artist.norm.callbacks.connect('changed', callback)
            update_scalarmappable(artist)
            self.assertEqual(len(events), 2)
            np.testing.assert_array_equal(artist.get_facecolors(), artist.cmap(artist.norm(artist.get_array())))
        finally:
            plt.close(fig)

    def test_empty_and_all_masked_autoscale_limits_and_errors(self):
        cmap = colors.ListedColormap(['red', 'blue'])
        cmap._ensure_inited()
        factories = (colors.Normalize, colors.CenteredNorm, lambda: colors.CenteredNorm(3),
                     lambda: colors.TwoSlopeNorm(1), colors.LogNorm, colors.AsinhNorm,
                     lambda: colors.PowerNorm(.6), colors.NoNorm)
        for factory in factories:
            for values in (np.ma.array([], dtype=np.float64),
                           np.ma.array([2., 3.], mask=True), np.ma.array([np.nan, 2.])):
                reference = factory()
                spec = declaration(reference)
                source = _native.ScalarMapping.prepare(values.data, np.ma.getmask(values))
                try:
                    expected = cmap(reference(values))
                    exception = None
                except (TypeError, ValueError) as error:
                    exception = type(error)
                with self.subTest(norm=type(reference).__name__, values=repr(values)):
                    np.testing.assert_equal(source.resolve_limits(spec), (reference.vmin, reference.vmax))
                    if exception is not None:
                        with self.assertRaises(exception):
                            source.map(spec, cmap._lut, np.empty(0))
                    else:
                        owner = source.map(spec, cmap._lut, np.empty(0))
                        np.testing.assert_array_equal(owner.query_rgba(), expected)


if __name__ == '__main__': unittest.main()
