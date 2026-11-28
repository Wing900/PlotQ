"""Real GPU contracts for standard multiAxes and shared linear coordinates."""
import itertools
import sys
import unittest

import numpy as np
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend", force=True)
from matplotlib import pyplot as plt
from matplotlib.transforms import Bbox


class MultiAxesContracts(unittest.TestCase):
    def tearDown(self):
        plt.close("all")

    def assert_color(self, pixels, ax, point, rgb):
        x, y = np.rint(ax.transData.transform(point)).astype(int)
        h, w = pixels.shape[:2]
        self.assertTrue(3 <= x < w-3 and 3 <= y < h-3, (x, y))
        patch = pixels[h-y-3:h-y+4, x-3:x+4, :3].astype(int)
        self.assertTrue(np.any(np.max(np.abs(patch-np.array(rgb)), axis=2) < 35),
                        (point, rgb, patch[3, 3].tolist()))

    def test_sharex_sharey_sixteen_mode_matrix(self):
        modes = (False, "all", "row", "col")
        colors = ("red", "blue", "lime", "magenta")
        rgbs = ((255, 0, 0), (0, 0, 255), (0, 255, 0), (255, 0, 255))
        for sx, sy in itertools.product(modes, repeat=2):
            with self.subTest(sharex=sx, sharey=sy):
                fig, axs = plt.subplots(2, 2, sharex=sx, sharey=sy, figsize=(6, 5), dpi=80)
                lines = []
                for ax, color in zip(axs.flat, colors):
                    line, = ax.plot([0, 1], [0, 1], color=color, linewidth=4)
                    lines.append(line)
                fig.canvas.draw()
                # Pin official group membership, limits, and default label hiding.
                for dim, mode in (("x", sx), ("y", sy)):
                    getter = lambda a: getattr(a, f"get_{dim}lim")()
                    group = getattr(axs[0, 0], f"get_shared_{dim}_axes")()
                    getattr(axs[0, 0], f"set_{dim}lim")(1.25, -0.25)
                    for r, c in itertools.product(range(2), repeat=2):
                        expected = ((r, c) == (0, 0) or mode == "all" or
                                    mode == "row" and r == 0 or mode == "col" and c == 0)
                        if (r, c) != (0, 0):
                            self.assertEqual(group.joined(axs[0, 0], axs[r, c]), expected)
                        np.testing.assert_allclose(getter(axs[r, c]),
                                                   (1.25, -0.25) if expected else (-0.05, 1.05))
                before = fig.canvas._gx_session.stats()["accepted_data_bytes"]
                identities = [fig.canvas._gx_adapters[line]._line_id for line in lines]
                fig.canvas.draw()
                self.assertEqual(fig.canvas._gx_session.stats()["accepted_data_bytes"], before)
                self.assertEqual([fig.canvas._gx_adapters[line]._line_id for line in lines], identities)
                pixels = fig.canvas.buffer_rgba()
                for i, (ax, rgb) in enumerate(zip(axs.flat, rgbs)):
                    self.assert_color(pixels, ax, (0.25, 0.25), rgb)
                    r, c = divmod(i, 2)
                    self.assertEqual(bool(ax.get_xticklabels()), not (sx in ("all", "col") and r == 0))
                    self.assertEqual(bool(ax.get_yticklabels()), not (sy in ("all", "row") and c == 1))
                self.assertEqual(fig.canvas._gx_receipt["submissions"], 1)
                self.assertNotIn("matplotlib.backends.backend_agg", sys.modules)
                plt.close(fig)

    def test_initial_shared_autoscale_unions_distinct_sibling_data(self):
        fig, axs = plt.subplots(2, 2, sharex="col", sharey="row", figsize=(6, 5), dpi=80)
        values = list(zip(axs.flat, (0, 10, 2, 12), (0, 2, 10, 12)))
        for ax, x, y in values:
            ax.plot([x, x+1], [y, y+1], color="red", linewidth=4)
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        for r, c in itertools.product(range(2), repeat=2):
            np.testing.assert_allclose(axs[r, c].get_xlim(), np.array([-0.15, 3.15])+10*c)
            np.testing.assert_allclose(axs[r, c].get_ylim(), np.array([-0.15, 3.15])+10*r)
        for ax, x, y in values:
            self.assert_color(pixels, ax, (x+0.5, y+0.5), (255, 0, 0))

    def test_mosaic_and_boolean_sharing_aliases(self):
        fig = plt.figure(figsize=(6, 4), dpi=80)
        axes = fig.subplot_mosaic([["left", "right_top"], ["left", "right_bottom"]],
                                  sharex=True, sharey=True)
        for ax in axes.values():
            ax.plot([0, 1], [0, 1], color="blue", linewidth=4)
        axes["left"].set_xlim(1.1, -0.1)
        axes["right_bottom"].set_ylim(1.1, -0.1)
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        self.assertEqual(len(fig.axes), 3)
        for ax in axes.values():
            self.assertEqual(ax.get_xlim(), (1.1, -0.1))
            self.assertEqual(ax.get_ylim(), (1.1, -0.1))
            self.assert_color(pixels, ax, (0.5, 0.5), (0, 0, 255))

    def test_shared_relim_update_remove_and_readd_axes(self):
        fig, axs = plt.subplots(2, 1, sharex=True, figsize=(5, 5), dpi=80)
        a, = axs[0].plot([0, 1], [0, 1], color="red", linewidth=4)
        b, = axs[1].plot([0, 1], [1, 0], color="blue", linewidth=4)
        fig.canvas.draw()
        accepted = fig.canvas._gx_session.stats()["accepted_data_bytes"]
        aid = fig.canvas._gx_adapters[a]._line_id
        b.set_xdata([0, 4])
        axs[1].relim()
        axs[1].autoscale_view()
        fig.canvas.draw()
        np.testing.assert_allclose(axs[0].get_xlim(), (-0.2, 4.2))
        self.assertEqual(axs[0].get_xlim(), axs[1].get_xlim())
        self.assertEqual(fig.canvas._gx_adapters[a]._line_id, aid)
        self.assertEqual(fig.canvas._gx_session.stats()["accepted_data_bytes"]-accepted, 32)
        self.assert_color(fig.canvas.buffer_rgba(), axs[1], (2, 0.5), (0, 0, 255))
        fig.delaxes(axs[1])
        fig.canvas.draw()
        self.assertNotIn(b, fig.canvas._gx_adapters)
        self.assertEqual(fig.canvas._gx_session.stats()["live_lines"], 1)
        replacement = fig.add_subplot(212, sharex=axs[0])
        c, = replacement.plot([0, 4], [0, 1], color="lime", linewidth=4)
        fig.canvas.draw()
        self.assertNotEqual(fig.canvas._gx_adapters[c]._line_id, aid)
        self.assertEqual(fig.canvas._gx_session.stats()["live_lines"], 2)
        self.assert_color(fig.canvas.buffer_rgba(), replacement, (2, 0.5), (0, 255, 0))

    def test_gridspec_viewports_clipping_and_resize_dpi(self):
        fig = plt.figure(figsize=(6, 4), dpi=80)
        gs = fig.add_gridspec(2, 2, width_ratios=(2, 1), height_ratios=(1, 2))
        axes = [fig.add_subplot(gs[:, 0]), fig.add_subplot(gs[0, 1]), fig.add_subplot(gs[1, 1])]
        for ax in axes:
            ax.set(xlim=(0, 1), ylim=(0, 1))
            ax.plot([-10, 10], [0.5, 0.5], color="red", linewidth=4)
        for dpi in (80, 120):
            fig.set_dpi(dpi)
            fig.canvas.draw()
            pixels = fig.canvas.buffer_rgba()
            self.assertEqual(pixels.shape, (4*dpi, 6*dpi, 4))
            mask = (pixels[:, :, 0] > 220) & (pixels[:, :, 1] < 60) & (pixels[:, :, 2] < 60)
            allowed = np.zeros(mask.shape, dtype=bool)
            for ax in axes:
                self.assert_color(pixels, ax, (0.5, 0.5), (255, 0, 0))
                x0, y0, x1, y1 = ax.bbox.extents
                allowed[max(0, int(pixels.shape[0]-y1)-2):int(pixels.shape[0]-y0)+3,
                        max(0, int(x0)-2):int(x1)+3] = True
            self.assertFalse(np.any(mask & ~allowed))
            self.assertEqual(fig.canvas._gx_receipt["submissions"], 1)

    def test_overlapping_axes_order_is_axes_then_child_zorder(self):
        fig = plt.figure(figsize=(4, 4), dpi=80)
        lower = fig.add_axes([0.15, 0.15, 0.7, 0.7], zorder=1)
        upper = fig.add_axes([0.15, 0.15, 0.7, 0.7], zorder=2)
        for ax in (lower, upper):
            ax.set(xlim=(0, 1), ylim=(0, 1))
        lower.plot([0, 1], [0.5, 0.5], color="red", linewidth=10, zorder=100)
        upper.plot([0.5, 0.5], [0, 1], color="blue", linewidth=10, zorder=0)
        fig.canvas.draw()
        self.assert_color(fig.canvas.buffer_rgba(), upper, (0.5, 0.5), (0, 0, 255))
        upper.set_zorder(0)
        fig.canvas.draw()
        self.assert_color(fig.canvas.buffer_rgba(), lower, (0.5, 0.5), (255, 0, 0))

    def test_twinx_twiny_limits_transforms_and_hidden_patch(self):
        for kind in ("twinx", "twiny"):
            with self.subTest(kind=kind):
                fig, ax = plt.subplots(figsize=(5, 4), dpi=80)
                twin = getattr(ax, kind)()
                ax.set(xlim=(0, 1), ylim=(0, 1))
                ax.plot([0, 1], [0.25, 0.25], color="red", linewidth=4)
                if kind == "twinx":
                    twin.set_ylim(0, 100)
                    twin.plot([0, 1], [75, 75], color="blue", linewidth=4)
                    p = (0.5, 75)
                    ax.set_xlim(1.2, -0.2)
                    self.assertEqual(ax.get_xlim(), twin.get_xlim())
                else:
                    twin.set_xlim(0, 100)
                    twin.plot([75, 75], [0, 1], color="blue", linewidth=4)
                    p = (75, 0.75)
                    ax.set_ylim(1.2, -0.2)
                    self.assertEqual(ax.get_ylim(), twin.get_ylim())
                fig.canvas.draw()
                pixels = fig.canvas.buffer_rgba()
                self.assertFalse(twin.patch.get_visible())
                self.assert_color(pixels, ax, (0.25, 0.25), (255, 0, 0))
                self.assert_color(pixels, twin, p, (0, 0, 255))
                plt.close(fig)

    def test_shared_equal_aspect_boxes_and_offcanvas_viewport(self):
        fig, axs = plt.subplots(1, 2, sharex=True, sharey=True, figsize=(6, 4), dpi=80)
        for ax in axs:
            ax.set(xlim=(0, 2), ylim=(0, 1), aspect="equal", adjustable="box")
            ax.plot([0, 2], [0, 1], color="red", linewidth=4)
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        for ax in axs:
            self.assertAlmostEqual(ax.bbox.width/ax.bbox.height, 2)
            self.assert_color(pixels, ax, (0.5, 0.25), (255, 0, 0))
        plt.close(fig)
        fig = plt.figure(figsize=(4, 4), dpi=80)
        ax = fig.add_axes([-0.2, 0.2, 0.6, 0.6])
        ax.set(xlim=(0, 1), ylim=(0, 1))
        ax.plot([-10, 10], [0.5, 0.5], color="red", linewidth=4)
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        self.assert_color(pixels, ax, (0.6, 0.5), (255, 0, 0))
        red = (pixels[:, :, 0] > 220) & (pixels[:, :, 1] < 60)
        self.assertGreater(np.count_nonzero(red), 100)
        self.assertFalse(np.any(red[:, 130:]))  # Axes right edge is128px.

    def test_locator_and_equal_aspect_use_official_active_box(self):
        fig = plt.figure(figsize=(6, 4), dpi=80)
        ax = fig.add_axes([0.1, 0.1, 0.8, 0.8])
        requested = Bbox.from_bounds(0.55, 0.2, 0.3, 0.6)
        ax.set_axes_locator(lambda axes, renderer: requested)
        ax.set(xlim=(0, 1), ylim=(0, 1), aspect="equal", adjustable="box")
        ax.plot([0, 1], [0, 1], color="red", linewidth=4)
        fig.canvas.draw()
        # Requested box is144x192px: equal aspect centers144x144px vertically.
        np.testing.assert_allclose(ax.bbox.bounds, (264, 88, 144, 144), atol=1e-6)
        self.assert_color(fig.canvas.buffer_rgba(), ax, (0.5, 0.5), (255, 0, 0))

    def test_bad_sibling_rolls_back_frame_and_recovers(self):
        fig, axs = plt.subplots(1, 2, figsize=(6, 3), dpi=80)
        for ax in axs:
            ax.plot([0, 1], [0, 1], color="red", linewidth=4)
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        count = fig.canvas._gx_renderer.stats()["frame_count"]
        axs[0].lines[0].set_color("blue")
        axs[1].lines[0].set_marker("o")
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
        self.assertEqual(fig.canvas._gx_renderer.stats()["frame_count"], count)
        axs[1].lines[0].set_marker("None")
        fig.canvas.draw()
        self.assert_color(fig.canvas.buffer_rgba(), axs[0], (0.5, 0.5), (0, 0, 255))

    def test_nested_axes_rejected_explicitly_and_hidden_nested_axes_ignored(self):
        fig, ax = plt.subplots()
        ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        inset = ax.inset_axes([0.2, 0.2, 0.4, 0.4])
        inset.plot([0, 1], [1, 0])
        with self.assertRaisesRegex(ValueError, "nested|child|inset"):
            fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
        inset.set_visible(False)
        fig.canvas.draw()

    def test_two_multiaxes_figures_are_independent_during_resize_and_close(self):
        a, aa = plt.subplots(2, 1, sharex=True, figsize=(4, 4), dpi=80)
        b, bb = plt.subplots(1, 2, sharey=True, figsize=(5, 3), dpi=80)
        for ax in aa:
            ax.plot([0, 1], [0, 1], color="red", linewidth=4)
        for ax in bb:
            ax.plot([0, 1], [1, 0], color="blue", linewidth=4)
        a.canvas.draw()
        b.canvas.draw()
        old = b.canvas.buffer_rgba()
        bstats = b.canvas._gx_renderer.stats().copy()
        a.set_size_inches(5, 5)
        a.set_dpi(100)
        aa[0].invert_xaxis()
        a.canvas.draw()
        self.assertEqual(a.canvas.buffer_rgba().shape, (500, 500, 4))
        self.assertEqual(b.canvas._gx_renderer.stats()["frame_count"], bstats["frame_count"])
        np.testing.assert_array_equal(b.canvas.buffer_rgba(), old)
        plt.close(a)
        bb[0].lines[0].set_color("lime")
        b.canvas.draw()
        self.assert_color(b.canvas.buffer_rgba(), bb[0], (0.5, 0.5), (0, 255, 0))


if __name__ == "__main__":
    unittest.main(verbosity=2)
