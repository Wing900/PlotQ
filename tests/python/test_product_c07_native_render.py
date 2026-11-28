"""Typed native render lifecycle and metric contracts; real DX12, no skips."""
import hashlib
from pathlib import Path
import unittest
import numpy as np
from matplotlib import font_manager
from matplotlib_gx import _native

FONT = font_manager.findfont(font_manager.FontProperties(family="DejaVu Sans"))
SHA = hashlib.sha256(Path(FONT).read_bytes()).hexdigest()


class NativeRenderContracts(unittest.TestCase):
    def setUp(self):
        self.lines = _native.LineSession()
        self.renderer = _native.FigureRenderer(self.lines)

    def tearDown(self):
        self.renderer.close()
        self.lines.close()

    def configure(self, w=128, h=64, dpi=100):
        self.renderer.configure_target(w, h, dpi, (255, 255, 255, 255), FONT, SHA)

    def test_explicit_configuration_metrics_and_detached_readback(self):
        with self.assertRaises(RuntimeError):
            self.renderer.readback_rgba()
        self.configure()
        for text in ("", " ", "gyp", "value", "−1"):
            metrics = self.renderer.measure_text(text, 12)
            self.assertTrue(all(np.isfinite(metrics)))
            self.assertTrue(all(v >= 0 for v in metrics))
        self.assertEqual(self.renderer.measure_text("", 12)[1:], (0, 0))
        self.assertEqual(self.renderer.measure_text(" ", 12)[1:], (0, 0))
        self.assertGreater(self.renderer.measure_text("gyp", 12)[2], 0)
        receipt = self.renderer.draw_frame(self.lines, {"items": []})
        self.assertEqual(receipt["submissions"], 1)
        pixels = self.renderer.readback_rgba()
        self.assertEqual(pixels.shape, (64, 128, 4))
        pixels[:] = 0
        self.assertTrue(np.all(self.renderer.readback_rgba() == 255))

    def test_owner_close_and_target_generations(self):
        self.configure()
        self.renderer.draw_frame(self.lines, {"items": []})
        with self.assertRaises(RuntimeError):
            self.renderer.draw_frame(_native.LineSession(), {"items": []})
        with self.assertRaises((ValueError, RuntimeError)):
            self.configure(2**32 - 1, 64)
        self.assertEqual(self.renderer.readback_rgba().shape, (64, 128, 4))
        self.configure(96, 80, 144)
        with self.assertRaises(RuntimeError):
            self.renderer.readback_rgba()
        self.renderer.draw_frame(self.lines, {"items": []})
        self.assertEqual(self.renderer.readback_rgba().shape, (80, 96, 4))
        self.lines.close()
        with self.assertRaises(RuntimeError):
            self.renderer.draw_frame(self.lines, {"items": []})
        self.renderer.close()
        self.renderer.close()
        self.assertTrue(self.renderer.stats()["closed"])
        with self.assertRaises(RuntimeError):
            self.renderer.readback_rgba()

    def test_bad_font_identity_and_invalid_description_refuse(self):
        with self.assertRaises((RuntimeError, ValueError)):
            self.renderer.configure_target(128, 64, 100, (255,)*4, FONT, "0"*64)
        self.configure()
        self.renderer.draw_frame(self.lines, {"items": []})
        old = self.renderer.readback_rgba()
        for items in ([{"kind": "unknown"}], [{"kind":"line", "id":123, "ranges":[0,1,0,1]}],
                      [{"kind":"rect", "bounds":[0,0,float("nan"),64], "color":[1,0,0,1]}]):
            with self.assertRaises((RuntimeError, ValueError)):
                self.renderer.draw_frame(self.lines, {"items": items})
            self.assertTrue(np.array_equal(old, self.renderer.readback_rgba()))


if __name__ == "__main__":
    unittest.main(verbosity=2)
